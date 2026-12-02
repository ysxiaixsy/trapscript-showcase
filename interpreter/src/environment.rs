use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::error::RuntimeError;
use crate::tokens::Token;
use crate::value::{Stash, Value};

// the bindings a running program can see: one scope's map, plus the scope that textually
// encloses it. the outermost scope is global, and the same one outlives each REPL line, which
// is how a session keeps its variables. lookup follows these links, never the order of calls,
// so scope stays static.
//
// an Environment is a handle: cloning it gives a second handle to the same scope, not a copy.
// a function keeps a handle to the scope it was declared in, so that scope has to be able to
// outlive the block that created it. that is why scopes are reference-counted instead of
// being pushed and popped
#[derive(Clone)]
pub struct Environment(Rc<RefCell<Scope>>);

struct Scope {
    values: HashMap<String, Value>,
    // the names in this scope that were declared with `locked`. a set beside the map, not a
    // flag on every value: locking belongs to the binding, and most bindings never have it
    locked: HashSet<String>,
    enclosing: Option<Environment>,
}

impl Environment {
    // the global scope: it has nothing around it
    pub fn new() -> Self {
        Self::with_enclosing(None)
    }

    // entering a block or a call: a fresh innermost scope around which this one sits. when the
    // last handle to it goes, its bindings go with it
    pub fn child(&self) -> Self {
        Self::with_enclosing(Some(self.clone()))
    }

    fn with_enclosing(enclosing: Option<Environment>) -> Self {
        Self(Rc::new(RefCell::new(Scope {
            values: HashMap::new(),
            locked: HashSet::new(),
            enclosing,
        })))
    }

    // natives and parameters: always binds in the innermost scope and never fails. both go
    // into a scope that was just made, so there is nothing there yet to collide with
    pub fn define(&self, name: &str, value: Value) {
        self.0.borrow_mut().values.insert(name.to_string(), value);
    }

    // hold, motion, and locked: binds in the innermost scope without looking outward, so a
    // block's declaration shadows an outer name instead of touching it. inserting over an
    // existing name is what makes redeclaration in one scope legal. the one name it refuses
    // to replace is a locked one: if a second declaration could take its place, locking it
    // would have promised nothing. an enclosing scope's lock doesn't count, because a new
    // binding in here is a different binding
    pub fn declare(&self, name: &Token, value: Value, locked: bool) -> Result<(), RuntimeError> {
        let mut scope = self.0.borrow_mut();
        if scope.locked.contains(&name.lexeme) {
            let message = format!("Can't redeclare locked '{}'.", name.lexeme);
            return Err(RuntimeError::new(name, message));
        }
        scope.values.insert(name.lexeme.clone(), value);
        if locked {
            scope.locked.insert(name.lexeme.clone());
        }
        Ok(())
    }

    // innermost scope first, then outward; the first match wins and hides any outer one
    pub fn get(&self, name: &Token) -> Result<Value, RuntimeError> {
        let environment = self.resolve(name)?;
        let scope = environment.0.borrow();
        scope
            .values
            .get(&name.lexeme)
            .cloned()
            .ok_or_else(|| undefined_variable(name))
    }

    // assignment searches the same way, and only updates. it must never fall back to creating a
    // binding, or every misspelled name in a program would quietly become a new variable. the
    // binding it finds is the one the name means here, so if that one is locked the assignment
    // is refused, rather than carrying on outward to some other binding of the same name
    pub fn assign(&self, name: &Token, value: Value) -> Result<(), RuntimeError> {
        let environment = self.resolve(name)?;
        let mut scope = environment.0.borrow_mut();
        if scope.locked.contains(&name.lexeme) {
            let message = format!("Can't assign to locked '{}'.", name.lexeme);
            return Err(RuntimeError::new(name, message));
        }
        match scope.values.get_mut(&name.lexeme) {
            Some(slot) => *slot = value,
            None => return Err(undefined_variable(name)),
        }
        Ok(())
    }

    // the innermost scope that binds this name. get and assign both start here, so they agree
    // on which binding a name means. a locked name is always bound in its own scope too, so
    // the lock is found in the scope this returns
    fn resolve(&self, name: &Token) -> Result<Environment, RuntimeError> {
        let mut environment = self.clone();
        loop {
            if environment.0.borrow().values.contains_key(&name.lexeme) {
                return Ok(environment);
            }
            let enclosing = environment.0.borrow().enclosing.clone();
            match enclosing {
                Some(outer) => environment = outer,
                None => return Err(undefined_variable(name)),
            }
        }
    }
}

// reading and assigning fail the same way, so their diagnostics cannot drift apart
fn undefined_variable(name: &Token) -> RuntimeError {
    RuntimeError::new(name, format!("Undefined variable '{}'.", name.lexeme))
}

// everything a deal could change, copied before it runs, so a failed deal can put it all back.
// code inside a deal can only reach what it can name: the scopes around it out to the
// globals, the scope each function in them was declared in, and the contents of each stash,
// stashes inside stashes included. so that is exactly what is copied, and nothing else
pub struct Snapshot {
    scopes: Vec<(Environment, HashMap<String, Value>, HashSet<String>)>,
    stashes: Vec<(Rc<Stash>, Vec<Value>)>,
}

impl Snapshot {
    // walks outward from the deal's scope, and into every function and stash it finds. each
    // scope and stash is copied once, so a function whose scope holds itself, or a stash that
    // holds itself, is copied once rather than forever. the walk keeps its own list of what is
    // left to visit instead of recursing, so a long chain can't overflow the host stack
    pub fn take(environment: &Environment) -> Self {
        let mut snapshot = Self {
            scopes: Vec::new(),
            stashes: Vec::new(),
        };
        let mut seen_scopes: HashSet<*const RefCell<Scope>> = HashSet::new();
        let mut seen_stashes: HashSet<*const Stash> = HashSet::new();
        let mut scopes = vec![environment.clone()];
        let mut values: Vec<Value> = Vec::new();

        while !scopes.is_empty() || !values.is_empty() {
            if let Some(scope) = scopes.pop() {
                if !seen_scopes.insert(Rc::as_ptr(&scope.0)) {
                    continue;
                }
                let inner = scope.0.borrow();
                values.extend(inner.values.values().cloned());
                if let Some(outer) = &inner.enclosing {
                    scopes.push(outer.clone());
                }
                let copy = (inner.values.clone(), inner.locked.clone());
                drop(inner);
                snapshot.scopes.push((scope, copy.0, copy.1));
            } else if let Some(value) = values.pop() {
                match value {
                    Value::Function(function) => scopes.push(function.closure.clone()),
                    Value::Stash(stash) => {
                        if !seen_stashes.insert(Rc::as_ptr(&stash)) {
                            continue;
                        }
                        let items = stash.items.borrow().clone();
                        values.extend(items.iter().cloned());
                        snapshot.stashes.push((stash, items));
                    }
                    _ => {}
                }
            }
        }
        snapshot
    }

    // writes every copy back into the scope or stash it came from. the same objects, not new
    // ones: closures and other names still point at them, and now see the old values again.
    // anything made during the deal is left alone; once the old values are back, nothing
    // outside the deal points at it any more
    pub fn restore(self) {
        for (scope, values, locked) in self.scopes {
            let mut inner = scope.0.borrow_mut();
            inner.values = values;
            inner.locked = locked;
        }
        for (stash, items) in self.stashes {
            *stash.items.borrow_mut() = items;
        }
    }
}
