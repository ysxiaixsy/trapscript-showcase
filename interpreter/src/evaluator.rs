use std::io::BufRead;
use std::rc::Rc;

use crate::ast::{Expr, Literal, Program, Stmt};
use crate::environment::{Environment, Snapshot};
use crate::error::{Failed, RuntimeError, Stop};
use crate::runtime::Runtime;
use crate::tokens::{Token, Tokentypes};
use crate::value::{Function, Value};

// how much of the interpreter's stack calls may fill before the next one is refused. every
// call runs on the host stack, so a motion that never stops calling itself would otherwise
// overflow it and abort the process. the quarter held back is for the last call's own body,
// which the parser has already limited to MAX_NESTING levels
const CALL_STACK_BYTES: usize = crate::STACK_BYTES / 4 * 3;

// what a bare expression statement does with its value. a `spittin` statement always emits;
// this only decides whether an expression statement does too, which is the single difference
// between running a program and inspecting one with --eval
#[derive(Clone, Copy)]
pub enum Output {
    // --eval, the Lab 3 contract: every expression statement shows its value
    EveryValue,
    // plain ./run and the Lab 4 contract: a program speaks only through `spittin`
    PrintOnly,
}

// how a statement finished. a typeshi has to end every block and loop between itself and its
// call, and a pause every block between itself and its spin, so each of them hands this back
// up instead of carrying on
enum Flow {
    // ran to its end: the next statement goes ahead
    Next,
    // a pause ran: stop, and let the nearest spin end
    Break,
    // a typeshi ran: stop, and give this value to the call
    Return(Value),
}

// emit values in source order so a later runtime failure preserves earlier output.
// the caller owns the environment, so bindings can outlive one call: a REPL line, in practice
pub fn evaluate(
    program: &Program,
    environment: &Environment,
    output: Output,
    input: &mut dyn BufRead,
    mut emit: impl FnMut(Value),
) -> Result<(), RuntimeError> {
    let mut interpreter = Interpreter {
        output,
        emit: &mut emit,
        stack_base: stack_address(),
        runtime: Runtime::new(input),
        line: 1,
    };
    // the parser rejects a typeshi outside a motion, so nothing at the top level can return.
    // an error that got this far is written up as a receipt if the program asked for one
    match interpreter.execute_all(&program.statements, environment) {
        Ok(_) => Ok(()),
        Err(mut error) => {
            if let Some(limits) = interpreter.runtime.receipts {
                error.receipt = Some(crate::receipt::render(&error, limits));
            }
            Err(error)
        }
    }
}

// roughly where the host stack has reached: the address of a local in the current frame
fn stack_address() -> usize {
    let marker = 0u8;
    std::hint::black_box(&marker) as *const u8 as usize
}

// what stays the same for a whole run, so the tree walk only has to pass the scope along
struct Interpreter<'a> {
    output: Output,
    emit: &'a mut dyn FnMut(Value),
    // where the host stack stood when the run began. calls measure their depth from here
    stack_base: usize,
    // what natives can read and change about the run in progress
    runtime: Runtime<'a>,
    // the line the step being charged belongs to: the statement being run, the spin whose
    // condition is being checked, or the call being made. an empty tank is reported here
    line: usize,
}

impl Interpreter<'_> {
    // statements run in source order. the first runtime error stops the rest, and so does the
    // first typeshi or pause
    fn execute_all(
        &mut self,
        statements: &[Stmt],
        environment: &Environment,
    ) -> Result<Flow, RuntimeError> {
        for statement in statements {
            match self.execute(statement, environment)? {
                Flow::Next => {}
                stopped => return Ok(stopped),
            }
        }
        Ok(Flow::Next)
    }

    fn execute(
        &mut self,
        statement: &Stmt,
        environment: &Environment,
    ) -> Result<Flow, RuntimeError> {
        self.line = statement_line(statement);
        // every statement costs a step, a block and a loop included, before any of it runs
        self.burn()?;
        match statement {
            // evaluated either way: the value is what gets dropped, never the work
            Stmt::Expression { expr, .. } | Stmt::Print { expr, .. } => {
                let value = self.evaluate_expression(expr, environment)?;
                if matches!(statement, Stmt::Print { .. })
                    || matches!(self.output, Output::EveryValue)
                {
                    (self.emit)(value);
                }
            }
            Stmt::Hold { name, initializer } => {
                // the name is bound only after the initializer finishes, so `hold x = x + 1;`
                // reads the previous x, even when that x lives in an enclosing scope and this
                // hold is about to shadow it. `hold y = y;` fails unless some scope has a y
                let value = self.evaluate_optional(initializer.as_ref(), environment)?;
                environment.declare(name, value, false)?;
            }
            // the same as a hold, except that the binding it makes refuses every later
            // assignment and redeclaration
            Stmt::Locked { name, value } => {
                let value = self.evaluate_expression(value, environment)?;
                environment.declare(name, value, true)?;
            }
            // a declaration is a hold whose value is a function. the function keeps the scope
            // it was declared in, and that scope now holds the function's own name, which is
            // all recursion needs
            Stmt::Motion(declaration) => {
                let function = Function {
                    declaration: Rc::clone(declaration),
                    closure: environment.clone(),
                };
                environment.declare(
                    &declaration.name,
                    Value::Function(Rc::new(function)),
                    false,
                )?;
            }
            Stmt::Return { value, .. } => {
                let value = self.evaluate_optional(value.as_ref(), environment)?;
                return Ok(Flow::Return(value));
            }
            Stmt::Pause { .. } => return Ok(Flow::Break),
            // only the chosen branch is executed. the other one is never walked, so a runtime
            // error sitting in it cannot fire
            Stmt::Ong {
                condition,
                then_branch,
                else_branch,
                ..
            } => {
                if is_truthy(&self.evaluate_expression(condition, environment)?) {
                    return self.execute(then_branch, environment);
                } else if let Some(branch) = else_branch {
                    return self.execute(branch, environment);
                }
            }
            // the condition is re-evaluated before every pass, so a body that changes what the
            // condition reads is what eventually stops the loop. a pause in the body stops it
            // as well and goes no further: the spin has ended, so the statement after it runs.
            // a typeshi stops it too, on its way out of the call
            Stmt::Spin {
                keyword,
                condition,
                body,
            } => {
                // an error leaving the loop notes the loop, for the receipt
                return self
                    .spin(keyword, condition, body, environment)
                    .map_err(|mut error| {
                        if self.runtime.receipts.is_some() {
                            error.trail.push(Stop::Spin { line: keyword.line });
                        }
                        error
                    });
            }
            // a deal happens completely or not at all. everything it could change is copied
            // before it runs; if it fails, the copies go back, so not even half of it stays
            // done. with a fallback, that runs instead and the program carries on. without
            // one, the error carries on too, after the program is back as it was. a typeshi or
            // pause inside it is a success, and passes up like any other. running out of gas is
            // put back like any failure but never caught: the fallback doesn't run, and the
            // error carries on, so a program that ran dry can't end as if it had finished
            Stmt::Deal {
                keyword,
                body,
                fallback,
            } => {
                let snapshot = Snapshot::take(environment);
                return match self.execute_all(body, &environment.child()) {
                    Ok(flow) => Ok(flow),
                    Err(mut error) => {
                        snapshot.restore();
                        match fallback {
                            Some(fallback) if !error.fatal => {
                                self.execute_all(fallback, &environment.child())
                            }
                            _ => {
                                if self.runtime.receipts.is_some() {
                                    error.trail.push(Stop::Deal { line: keyword.line });
                                }
                                Err(error)
                            }
                        }
                    }
                };
            }
            // the block's scope is released when this arm ends, however it ends, unless a
            // function declared inside it is still holding on. the enclosing scope was never
            // replaced, so there is nothing to restore after an error
            Stmt::Block { statements, .. } => {
                return self.execute_all(statements, &environment.child());
            }
        }
        Ok(Flow::Next)
    }

    // each condition check costs a step too, so even `spin (nocap) {}` runs dry
    fn spin(
        &mut self,
        keyword: &Token,
        condition: &Expr,
        body: &Stmt,
        environment: &Environment,
    ) -> Result<Flow, RuntimeError> {
        while {
            self.line = keyword.line;
            self.burn()?;
            is_truthy(&self.evaluate_expression(condition, environment)?)
        } {
            match self.execute(body, environment)? {
                Flow::Next => {}
                Flow::Break => break,
                Flow::Return(value) => return Ok(Flow::Return(value)),
            }
        }
        Ok(Flow::Next)
    }

    // walk the tree directly: evaluate the children first, then apply the operator to their
    // values
    fn evaluate_expression(
        &mut self,
        expr: &Expr,
        environment: &Environment,
    ) -> Result<Value, RuntimeError> {
        match expr {
            Expr::Literal(literal) => Ok(match literal {
                Literal::Number(value) => Value::Number(*value),
                Literal::String(value) => Value::String(value.clone()),
                Literal::Boolean(value) => Value::Boolean(*value),
                Literal::Nil => Value::Nil,
            }),
            Expr::Grouping(expr) => self.evaluate_expression(expr, environment),
            Expr::Variable(name) => environment.get(name),
            // the right side runs first, and the assignment's own value is what it produces,
            // which is why `spittin x = 1;` and `a = b = 1;` work
            Expr::Assign { name, value } => {
                let value = self.evaluate_expression(value, environment)?;
                environment.assign(name, value.clone())?;
                Ok(value)
            }
            Expr::Unary { operator, right } => {
                let right = self.evaluate_expression(right, environment)?;
                match operator.token_type {
                    Tokentypes::Minus => match right {
                        Value::Number(value) => Ok(Value::Number(-value)),
                        _ => Err(RuntimeError::new(operator, "Operand must be a number.")
                            .with_failed(Failed::Unary {
                                operator: operator.lexeme.clone(),
                                right,
                            })),
                    },
                    // ! takes any value on purpose: the truthiness rule decides, so there is
                    // nothing to type check
                    Tokentypes::Not => Ok(Value::Boolean(!is_truthy(&right))),
                    _ => Err(unsupported_operator(operator)),
                }
            }
            // the left operand settles the answer whenever it can, and then the right one is
            // never evaluated: no side effects, no runtime errors. the result is whichever
            // operand decided, itself, not a boolean made from it
            Expr::Logical {
                left,
                operator,
                right,
            } => {
                let left = self.evaluate_expression(left, environment)?;
                let settled = match operator.token_type {
                    Tokentypes::Or => is_truthy(&left),
                    Tokentypes::And => !is_truthy(&left),
                    _ => return Err(unsupported_operator(operator)),
                };
                if settled {
                    Ok(left)
                } else {
                    self.evaluate_expression(right, environment)
                }
            }
            // the callee, then each argument left to right, then the call. the callee is
            // checked only after the arguments have run, so an error inside an argument is
            // the one reported
            Expr::Call {
                callee,
                paren,
                arguments,
            } => {
                let callee = self.evaluate_expression(callee, environment)?;
                let values = arguments
                    .iter()
                    .map(|argument| self.evaluate_expression(argument, environment))
                    .collect::<Result<Vec<_>, _>>()?;
                // a call costs a step whatever it calls, so a loop of native calls burns gas too
                self.line = paren.line;
                self.burn()?;
                match callee {
                    Value::Function(function) => self.call(&function, values, paren),
                    // a native runs in the host, so there is no scope to make and no body to
                    // walk. its count is checked first, the same as a motion's. a failure keeps
                    // the call and its arguments for the receipt
                    Value::Native(native) => {
                        let checked =
                            check_arity(paren, native.arity, values.len()).and_then(|()| {
                                self.runtime.line = paren.line;
                                (native.run)(&mut self.runtime, &values)
                                    .map_err(|message| RuntimeError::new(paren, message))
                            });
                        checked.map_err(|error| {
                            error.with_failed(Failed::Call {
                                callee: Value::Native(native),
                                arguments: values,
                            })
                        })
                    }
                    callee => Err(
                        RuntimeError::new(paren, "Can only call motions.").with_failed(
                            Failed::Call {
                                callee,
                                arguments: values,
                            },
                        ),
                    ),
                }
            }
            Expr::Binary {
                left,
                operator,
                right,
            } => {
                // evaluate in source order and propagate the first operand error
                let left = self.evaluate_expression(left, environment)?;
                let right = self.evaluate_expression(right, environment)?;
                binary(operator, left, right)
            }
        }
    }

    // one step from the tank. running dry is a runtime error on the line the walk had reached
    fn burn(&mut self) -> Result<(), RuntimeError> {
        self.runtime
            .gas
            .burn()
            .map_err(|message| RuntimeError::at_line(self.line, message).fatal())
    }

    // a missing initializer or typeshi value is nil
    fn evaluate_optional(
        &mut self,
        expr: Option<&Expr>,
        environment: &Environment,
    ) -> Result<Value, RuntimeError> {
        match expr {
            Some(expr) => self.evaluate_expression(expr, environment),
            None => Ok(Value::Nil),
        }
    }

    // run a function's body in a new scope that holds its parameters. that scope sits inside
    // the one the function was declared in, not the caller's, so the body reads names from
    // where it was written
    fn call(
        &mut self,
        function: &Rc<Function>,
        arguments: Vec<Value>,
        paren: &Token,
    ) -> Result<Value, RuntimeError> {
        let declaration = &function.declaration;
        if let Err(error) = check_arity(paren, declaration.params.len(), arguments.len()) {
            return Err(error.with_failed(Failed::Call {
                callee: Value::Function(Rc::clone(function)),
                arguments,
            }));
        }
        if self.stack_base.abs_diff(stack_address()) > CALL_STACK_BYTES {
            return Err(RuntimeError::new(paren, "Stack overflow."));
        }

        // a receipt shows what each call was given, so the arguments are copied before the
        // body can change them, but only once the program has asked for receipts
        let given = self.runtime.receipts.is_some().then(|| arguments.clone());
        let scope = function.closure.child();
        for (param, argument) in declaration.params.iter().zip(arguments) {
            scope.define(&param.lexeme, argument);
        }

        // running off the end of the body is the same as a bare `typeshi;`. the parser only
        // allows a pause inside a spin of the same body, so one can never reach this far
        match self.execute_all(&declaration.body, &scope) {
            Ok(Flow::Return(value)) => Ok(value),
            Ok(Flow::Next | Flow::Break) => Ok(Value::Nil),
            Err(mut error) => {
                // the check is made again here, not just at the start of the call: a motion
                // that turned receipts on partway through is still a place the error left
                if self.runtime.receipts.is_some() {
                    error.trail.push(Stop::Call {
                        name: declaration.name.lexeme.clone(),
                        params: declaration
                            .params
                            .iter()
                            .map(|p| p.lexeme.clone())
                            .collect(),
                        arguments: given,
                        line: paren.line,
                    });
                }
                Err(error)
            }
        }
    }
}

// the line a statement starts on: its own token's when it has one, otherwise the line the
// parser recorded for it
fn statement_line(statement: &Stmt) -> usize {
    match statement {
        Stmt::Expression { line, .. }
        | Stmt::Print { line, .. }
        | Stmt::Block { line, .. }
        | Stmt::Ong { line, .. }
        | Stmt::Return { line, .. }
        | Stmt::Pause { line } => *line,
        Stmt::Hold { name, .. } | Stmt::Locked { name, .. } => name.line,
        Stmt::Motion(declaration) => declaration.name.line,
        Stmt::Spin { keyword, .. } | Stmt::Deal { keyword, .. } => keyword.line,
    }
}

// only cap and nil are falsey. zero and the empty string are truthy, and writing the rule
// once is what stops !, the conditionals, and the logical operators from disagreeing about it
fn is_truthy(value: &Value) -> bool {
    !matches!(value, Value::Boolean(false) | Value::Nil)
}

// motions and natives both ask here, so a wrong count reads the same whichever was called
fn check_arity(paren: &Token, expected: usize, got: usize) -> Result<(), RuntimeError> {
    if expected == got {
        return Ok(());
    }
    Err(RuntimeError::new(
        paren,
        format!("Expected {expected} arguments but got {got}."),
    ))
}

// apply a binary operator to operands that have already been evaluated. a failure keeps both
// operands, so a receipt can show exactly what was combined
fn binary(operator: &Token, left: Value, right: Value) -> Result<Value, RuntimeError> {
    if let Tokentypes::Plus = operator.token_type {
        return add(operator, left, right);
    }
    numeric(operator, &left, &right).map_err(|error| {
        error.with_failed(Failed::Binary {
            left,
            operator: operator.lexeme.clone(),
            right,
        })
    })
}

// every operator but + reads its operands without taking them, so they are still there for the
// receipt when it fails
fn numeric(operator: &Token, left: &Value, right: &Value) -> Result<Value, RuntimeError> {
    // the arithmetic and comparison operators share one operand check
    let numeric = |apply: fn(f64, f64) -> Value| {
        let (left, right) = number_operands(operator, left, right)?;
        Ok(apply(left, right))
    };
    match operator.token_type {
        Tokentypes::Minus => numeric(|left, right| Value::Number(left - right)),
        Tokentypes::Star => numeric(|left, right| Value::Number(left * right)),
        // the operand check comes first, so a string divided by zero is a type error
        Tokentypes::Slash => {
            let (left, right) = number_operands(operator, left, right)?;
            if right == 0.0 {
                return Err(RuntimeError::new(operator, "Division by zero."));
            }
            Ok(Value::Number(left / right))
        }
        // comparison is numbers only, and answers with a boolean rather than a number
        Tokentypes::LessThan => numeric(|left, right| Value::Boolean(left < right)),
        Tokentypes::LessThanEqual => numeric(|left, right| Value::Boolean(left <= right)),
        Tokentypes::GreaterThan => numeric(|left, right| Value::Boolean(left > right)),
        Tokentypes::GreaterThanEqual => numeric(|left, right| Value::Boolean(left >= right)),
        // equality takes any pair. Value compares its variant first, so a number and a
        // string are unequal rather than an error, and nil equals only nil
        Tokentypes::EqualEqual => Ok(Value::Boolean(left == right)),
        Tokentypes::NotEqual => Ok(Value::Boolean(left != right)),
        _ => Err(unsupported_operator(operator)),
    }
}

// + is the one operator that takes two kinds: it adds numbers and joins strings
fn add(operator: &Token, left: Value, right: Value) -> Result<Value, RuntimeError> {
    match (left, right) {
        (Value::Number(left), Value::Number(right)) => Ok(Value::Number(left + right)),
        (Value::String(mut left), Value::String(right)) => {
            left.push_str(&right);
            Ok(Value::String(left))
        }
        (left, right) => Err(RuntimeError::new(
            operator,
            "Operands must be two numbers or two strings.",
        )
        .with_failed(Failed::Binary {
            left,
            operator: operator.lexeme.clone(),
            right,
        })),
    }
}

// every operator that needs two numbers asks here, so their diagnostics cannot drift apart
fn number_operands(
    operator: &Token,
    left: &Value,
    right: &Value,
) -> Result<(f64, f64), RuntimeError> {
    match (left, right) {
        (Value::Number(left), Value::Number(right)) => Ok((*left, *right)),
        _ => Err(RuntimeError::new(operator, "Operands must be numbers.")),
    }
}

// the parser never builds any other operator into a unary or binary node. this reports a
// diagnostic instead of panicking if the grammar ever grows one the evaluator has not met
fn unsupported_operator(operator: &Token) -> RuntimeError {
    RuntimeError::new(operator, "Unsupported operator.")
}
