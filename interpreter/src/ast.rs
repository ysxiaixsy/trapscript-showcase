use std::rc::Rc;

use crate::tokens::Token;

// one root owns every statement in source order
pub struct Program {
    pub statements: Vec<Stmt>,
}

// what a `motion` declares. the parameters and the body share one scope when it is called,
// so the body is the statements between the braces rather than a Block node
pub struct FunctionDecl {
    pub name: Token,
    pub params: Vec<Token>,
    pub body: Vec<Stmt>,
}

// every statement knows the line it starts on, so a step it costs, or a tank that runs dry on
// it, is reported where it really happened. the ones with a token of their own (a name or a
// keyword) take the line from that token instead
pub enum Stmt {
    Expression {
        expr: Expr,
        line: usize,
    },
    // spittin: the statement that makes a program's results observable
    Print {
        expr: Expr,
        line: usize,
    },
    // hold: creates a binding. the name keeps its whole token so errors can report its line
    Hold { name: Token, initializer: Option<Expr> },
    // locked: creates a binding that can never be assigned to or redeclared. it always has a
    // value, because there would be no later chance to give it one
    Locked { name: Token, value: Expr },
    // { ... }: its statements run in a new innermost scope that ends at the closing brace
    Block {
        statements: Vec<Stmt>,
        line: usize,
    },
    // ong / wait / nah. the branches are statements, so either can be a block or another ong,
    // which is how `wait` needs no node of its own: the parser folds a chain into nested Ongs
    Ong {
        line: usize,
        condition: Expr,
        then_branch: Box<Stmt>,
        else_branch: Option<Box<Stmt>>,
    },
    // spin: re-tests the condition before every pass, so a false condition runs the body zero times.
    // the keyword keeps its token so a loop that runs out of gas can say which loop it was
    Spin {
        keyword: Token,
        condition: Expr,
        body: Box<Stmt>,
    },
    // motion: shared rather than owned, because the function value it creates has to outlive
    // this tree. a REPL line's tree is dropped when the line ends; its functions stay callable
    Motion(Rc<FunctionDecl>),
    // typeshi: ends the call it runs in. no expression means the call produces nil
    Return {
        value: Option<Expr>,
        line: usize,
    },
    // pause: ends the nearest spin around it, and nothing further out
    Pause {
        line: usize,
    },
    // deal { ... } we out { ... }: the body happens completely or not at all. if it fails,
    // everything it could have changed is put back and the fallback, when there is one, runs
    // instead. the keyword keeps its token so a receipt can say which deal was run back
    Deal {
        keyword: Token,
        body: Vec<Stmt>,
        fallback: Option<Vec<Stmt>>,
    },
}

// the source value a literal node holds
#[derive(Debug, Clone)]
pub enum Literal {
    Number(f64),
    String(String),
    Boolean(bool),
    Nil,
}

// one node of the syntax tree. operands are boxed because a node can't contain itself directly,
// only a pointer to another node. operators keep the whole token so Lab 3 can report its line
#[derive(Debug, Clone)]
pub enum Expr {
    Literal(Literal),
    Grouping(Box<Expr>),
    Unary { operator: Token, right: Box<Expr> },
    Binary { left: Box<Expr>, operator: Token, right: Box<Expr> },
    // && and ||. kept apart from Binary because the right operand may never be evaluated
    Logical { left: Box<Expr>, operator: Token, right: Box<Expr> },
    // callee(arguments). the opening parenthesis is kept so a failed call can report its line
    Call { callee: Box<Expr>, paren: Token, arguments: Vec<Expr> },
    Variable(Token),
    Assign { name: Token, value: Box<Expr> },
}
