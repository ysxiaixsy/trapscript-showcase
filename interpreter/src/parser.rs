use std::rc::Rc;

use crate::ast::{Expr, FunctionDecl, Literal, Program, Stmt};
use crate::tokens::{LiteralValue, Token, Tokentypes};

// the deepest a statement's tree can get on the command line, counting each enclosing block
// and each expression level. the parser, the evaluator, the printer, and dropping the tree all
// recurse once per level, so the limit has to fit inside the stack a session runs on:
// STACK_BYTES on the command line. past it the parser reports a syntax error, because
// overflowing the stack aborts the process. a host with a smaller stack sets a lower limit
// through crate::Limits
pub const MAX_NESTING: usize = 10_000;

// a syntax error, already formatted with its line: [line 1] Error at ')': Expect expression.
pub struct ParseError {
    pub message: String,
}

// recursive descent: one function per grammar rule, each calling the rule below it.
// the cursor tracks the token stream; the call stack tracks expression nesting
pub struct Parser {
    tokens: Vec<Token>,
    current: usize,
    // how deep the tree of the current statement reaches so far: the levels above the rule
    // that is running, plus the height of what that rule has already built
    depth: usize,
    // how many blocks enclose the statement being parsed. its expressions start this deep
    block_depth: usize,
    // how many motion bodies enclose the statement being parsed. zero means top-level code,
    // where there is no call for a typeshi to end
    function_depth: usize,
    // how many spins enclose the statement being parsed, counting only the ones in the same
    // motion body. zero means there is no loop here for a pause to end
    loop_depth: usize,
    // every syntax error so far. a block records its own statements' errors here and keeps
    // going, so one mistake inside braces doesn't throw away the rest of the block
    errors: Vec<ParseError>,
    // the deepest a statement's tree may get: MAX_NESTING on the command line
    max_nesting: usize,
    // added after the limit in a nesting error, to say whose limit it is. empty on the command
    // line, so its messages stay as they were
    nesting_note: &'static str,
}

impl Parser {
    pub fn new(tokens: Vec<Token>, max_nesting: usize, nesting_note: &'static str) -> Parser {
        Parser {
            tokens,
            current: 0,
            depth: 0,
            block_depth: 0,
            function_depth: 0,
            loop_depth: 0,
            errors: Vec::new(),
            max_nesting,
            nesting_note,
        }
    }

    // program -> declaration* EOF
    // collect every syntax error; return a root only on success
    pub fn parse(&mut self) -> Result<Program, Vec<ParseError>> {
        let mut statements = Vec::new();

        while !self.is_at_end() {
            if let Some(statement) = self.recovering_declaration() {
                statements.push(statement);
            }
        }

        if self.errors.is_empty() {
            Ok(Program { statements })
        } else {
            Err(std::mem::take(&mut self.errors))
        }
    }

    // one declaration at the program's top level or inside a block. a failure is recorded and
    // the cursor moves to the next statement boundary, so parsing can carry on from there
    fn recovering_declaration(&mut self) -> Option<Stmt> {
        let statement_start = self.current;
        self.depth = self.block_depth;
        match self.declaration() {
            Ok(statement) => Some(statement),
            Err(error) => {
                self.errors.push(error);
                self.synchronize(statement_start);
                None
            }
        }
    }

    // declaration -> motionDeclaration | holdDeclaration | lockedDeclaration | statement
    fn declaration(&mut self) -> Result<Stmt, ParseError> {
        if self.match_types(&[Tokentypes::Motion]) {
            return self.motion_declaration();
        }
        if self.match_types(&[Tokentypes::Hold]) {
            return self.hold_declaration();
        }
        if self.match_types(&[Tokentypes::Locked]) {
            return self.locked_declaration();
        }
        self.statement()
    }

    // motionDeclaration -> "motion" IDENTIFIER "(" parameters? ")" block
    // parameters        -> IDENTIFIER ( "," IDENTIFIER )*
    fn motion_declaration(&mut self) -> Result<Stmt, ParseError> {
        let (name, params) = match self.motion_header() {
            Ok(header) => header,
            Err(error) => {
                self.skip_motion_body();
                return Err(error);
            }
        };

        // the count comes back down before the error is looked at, so a broken body can't
        // leave the rest of the file believing it is still inside a motion
        // a motion's body starts with no loops around it, even when the declaration itself
        // sits inside a spin: a pause in the body would run during a call, not during that spin
        self.function_depth += 1;
        let loops_outside = std::mem::replace(&mut self.loop_depth, 0);
        let body = self.block_statements();
        self.loop_depth = loops_outside;
        self.function_depth -= 1;

        Ok(Stmt::Motion(Rc::new(FunctionDecl {
            name,
            params,
            body: body?,
        })))
    }

    // everything from the name through the `{` that opens the body
    fn motion_header(&mut self) -> Result<(Token, Vec<Token>), ParseError> {
        let name = self.identifier("Expect motion name.")?;

        self.consume(Tokentypes::LeftParen, "Expect '(' after motion name.")?;
        let mut params: Vec<Token> = Vec::new();
        if !self.check(&Tokentypes::RightParen) {
            loop {
                let param = self.identifier("Expect parameter name.")?;
                // a call binds every parameter in one scope, so a repeated name would silently
                // lose the earlier argument. nothing useful can be meant by it
                if params.iter().any(|earlier| earlier.lexeme == param.lexeme) {
                    let message = format!("Duplicate parameter name '{}'.", param.lexeme);
                    return Err(self.error(&param, &message));
                }
                params.push(param);
                if !self.match_types(&[Tokentypes::Comma]) {
                    break;
                }
            }
        }
        self.consume(Tokentypes::RightParen, "Expect ')' after parameters.")?;

        self.consume(Tokentypes::LeftBrace, "Expect '{' before motion body.")?;
        Ok((name, params))
    }

    // called after a broken header: skip the body that usually still follows it. left where
    // it is, that body would be parsed as a top-level block, and every typeshi inside it
    // reported a second time as being outside a motion
    fn skip_motion_body(&mut self) {
        while !self.is_at_end()
            && !matches!(
                self.peek().token_type,
                Tokentypes::LeftBrace | Tokentypes::RightBrace | Tokentypes::Semicolon
            )
        {
            self.advance();
        }
        if self.match_types(&[Tokentypes::LeftBrace]) {
            self.skip_to_matching_brace();
        }
    }

    // holdDeclaration -> "hold" IDENTIFIER ( "=" expression )? ";"
    fn hold_declaration(&mut self) -> Result<Stmt, ParseError> {
        let name = self.identifier("Expect variable name.")?;

        let initializer = if self.match_types(&[Tokentypes::Equal]) {
            Some(self.expression()?)
        } else {
            None
        };

        self.end_statement("variable declaration")?;
        Ok(Stmt::Hold { name, initializer })
    }

    // lockedDeclaration -> "locked" IDENTIFIER "=" expression ";"
    // the value is required where hold's is optional: a locked name can never be assigned
    // later, so one declared without a value would be stuck at nil for good
    fn locked_declaration(&mut self) -> Result<Stmt, ParseError> {
        let name = self.identifier("Expect variable name.")?;

        self.consume(Tokentypes::Equal, "Expect '=' after locked name.")?;
        let value = self.expression()?;

        self.end_statement("variable declaration")?;
        Ok(Stmt::Locked { name, value })
    }

    // statement -> block | ongStatement | spinStatement | pauseStatement | dealStatement
    //            | returnStatement | printStatement | expressionStatement
    // the leading token is the only thing that distinguishes them, so one token of
    // lookahead picks the branch and no backtracking is needed
    fn statement(&mut self) -> Result<Stmt, ParseError> {
        if self.match_types(&[Tokentypes::LeftBrace]) {
            return self.block();
        }
        if self.match_types(&[Tokentypes::Ong]) {
            return self.ong_statement();
        }
        if self.match_types(&[Tokentypes::Spin]) {
            return self.spin_statement();
        }
        if self.match_types(&[Tokentypes::Pause]) {
            return self.pause_statement();
        }
        if self.match_types(&[Tokentypes::Deal]) {
            return self.deal_statement();
        }
        if self.match_types(&[Tokentypes::Typeshi]) {
            return self.return_statement();
        }
        if self.match_types(&[Tokentypes::Spittin]) {
            return self.print_statement();
        }
        self.expression_statement()
    }

    // pauseStatement -> "pause" ";"
    // a pause with no spin to end is rejected here, the same way a stray typeshi is, so the
    // evaluator never meets one it has nowhere to send
    fn pause_statement(&mut self) -> Result<Stmt, ParseError> {
        let keyword = self.previous().clone();
        if self.loop_depth == 0 {
            return Err(self.error(&keyword, "Can't use 'pause' outside a spin."));
        }
        self.end_statement("pause")?;
        Ok(Stmt::Pause { line: keyword.line })
    }

    // returnStatement -> "typeshi" expression? ";"
    // a typeshi with no call to end is rejected here, before anything runs, so the evaluator
    // never has to decide what one would mean at the top level
    fn return_statement(&mut self) -> Result<Stmt, ParseError> {
        let keyword = self.previous().clone();
        if self.function_depth == 0 {
            return Err(self.error(&keyword, "Can't use 'typeshi' outside a motion."));
        }

        let value = if self.check(&Tokentypes::Semicolon) {
            None
        } else {
            Some(self.expression()?)
        };

        self.end_statement("typeshi value")?;
        Ok(Stmt::Return {
            value,
            line: keyword.line,
        })
    }

    // ongStatement -> "ong" "(" expression ")" statement
    //                 ( "wait" "(" expression ")" statement )* ( "nah" statement )?
    //
    // `wait` is sugar: each one becomes the else branch of the ong before it, holding another
    // ong. so the tree only ever has condition / then / else, and the evaluator needs one arm
    // rather than a chain. that also gives the dangling-else answer for free, because the
    // innermost unfinished ong is the call that is holding the parser when `nah` turns up
    fn ong_statement(&mut self) -> Result<Stmt, ParseError> {
        // the ong or wait that was just consumed
        let line = self.previous().line;
        let condition = self.parenthesized_condition("ong")?;
        let then_branch = Box::new(self.statement()?);

        let else_branch = if self.match_types(&[Tokentypes::Wait]) {
            // recursing is what nests the chain: this wait is the else of the ong above it
            Some(Box::new(self.ong_statement()?))
        } else if self.match_types(&[Tokentypes::Nah]) {
            Some(Box::new(self.statement()?))
        } else {
            None
        };

        Ok(Stmt::Ong {
            line,
            condition,
            then_branch,
            else_branch,
        })
    }

    // spinStatement -> "spin" "(" expression ")" statement
    fn spin_statement(&mut self) -> Result<Stmt, ParseError> {
        let keyword = self.previous().clone();
        let condition = self.parenthesized_condition("spin")?;
        // the count comes back down before the error is looked at, so a broken body can't
        // leave the rest of the file believing it is still inside a spin
        self.loop_depth += 1;
        let body = self.statement();
        self.loop_depth -= 1;
        Ok(Stmt::Spin {
            keyword,
            condition,
            body: Box::new(body?),
        })
    }

    // both control forms wrap their condition in parentheses, so the brackets are demanded once
    fn parenthesized_condition(&mut self, keyword: &str) -> Result<Expr, ParseError> {
        self.consume(
            Tokentypes::LeftParen,
            &format!("Expect '(' after {keyword}."),
        )?;
        let condition = self.expression()?;
        self.consume(Tokentypes::RightParen, "Expect ')' after condition.")?;
        Ok(condition)
    }

    // dealStatement -> "deal" block ( "we" "out" block )?
    // both parts must be blocks: a deal is about a group of changes, and braces make plain
    // where the group starts and ends
    fn deal_statement(&mut self) -> Result<Stmt, ParseError> {
        let keyword = self.previous().clone();
        self.consume(Tokentypes::LeftBrace, "Expect '{' after deal.")?;
        let body = self.block_statements()?;
        let fallback = if self.we_out_follows() {
            self.advance();
            self.advance();
            self.consume(Tokentypes::LeftBrace, "Expect '{' after we out.")?;
            Some(self.block_statements()?)
        } else {
            None
        };
        Ok(Stmt::Deal {
            keyword,
            body,
            fallback,
        })
    }

    // block -> "{" declaration* "}"
    // a block is a statement, so it nests anywhere a statement can, and its closing brace
    // ends it: no semicolon follows
    fn block(&mut self) -> Result<Stmt, ParseError> {
        let line = self.previous().line;
        Ok(Stmt::Block {
            statements: self.block_statements()?,
            line,
        })
    }

    // the declarations between a `{` that was just consumed and its `}`. a motion body is
    // these same statements without the Block node, so both come through here and a motion
    // counts toward the nesting limit exactly as a block does
    fn block_statements(&mut self) -> Result<Vec<Stmt>, ParseError> {
        let brace = self.previous().clone();
        if self.block_depth >= self.max_nesting {
            let message = format!(
                "Blocks nested too deeply (limit is {} levels{}).",
                self.max_nesting, self.nesting_note
            );
            let error = self.error(&brace, &message);
            // skip to this block's own closing brace without recursing, which is the point
            // of the limit, so its closers don't each come back as a stray '}' error
            self.skip_to_matching_brace();
            return Err(error);
        }
        self.block_depth += 1;

        let mut statements = Vec::new();
        while !self.check(&Tokentypes::RightBrace) && !self.is_at_end() {
            if let Some(statement) = self.recovering_declaration() {
                statements.push(statement);
            }
        }

        self.block_depth -= 1;
        self.consume(Tokentypes::RightBrace, "Expect '}' after block.")?;
        Ok(statements)
    }

    // printStatement -> "spittin" expression ";"
    fn print_statement(&mut self) -> Result<Stmt, ParseError> {
        let line = self.previous().line;
        let expr = self.expression()?;
        self.end_statement("spittin value")?;
        Ok(Stmt::Print { expr, line })
    }

    // expressionStatement -> expression ";"
    fn expression_statement(&mut self) -> Result<Stmt, ParseError> {
        let line = self.peek().line;
        let expr = self.expression()?;
        self.end_statement("expression")?;
        Ok(Stmt::Expression { expr, line })
    }

    // ----- grammar rules, loosest-binding first -----

    // expression → assignment
    fn expression(&mut self) -> Result<Expr, ParseError> {
        self.assignment()
    }

    // assignment → IDENTIFIER "=" assignment | logicOr
    // the left side parses as an ordinary expression first: one token of lookahead can't tell
    // `a = 1` from `a + 1`. finding "=" afterwards is what checks that it was a bare name
    fn assignment(&mut self) -> Result<Expr, ParseError> {
        let expr = self.logic_or()?;

        if self.match_types(&[Tokentypes::Equal]) {
            let equals = self.previous().clone();
            self.nest(&equals)?;
            // calling itself is what makes a = b = 1 group from the right
            let value = self.assignment()?;
            return match expr {
                Expr::Variable(name) => Ok(Expr::Assign {
                    name,
                    value: Box::new(value),
                }),
                _ => Err(self.error(&equals, "Invalid assignment target.")),
            };
        }

        Ok(expr)
    }

    // logicOr → logicAnd ( "||" logicAnd )*
    // || sits below && so that a || b && c reads as a || (b && c), the usual reading
    fn logic_or(&mut self) -> Result<Expr, ParseError> {
        self.binary_level(&[Tokentypes::Or], Self::logic_and, logical)
    }

    // logicAnd → equality ( "&&" equality )*
    fn logic_and(&mut self) -> Result<Expr, ParseError> {
        self.binary_level(&[Tokentypes::And], Self::equality, logical)
    }

    // equality → comparison ( ( "!=" | "==" ) comparison )*
    fn equality(&mut self) -> Result<Expr, ParseError> {
        self.binary_level(
            &[Tokentypes::NotEqual, Tokentypes::EqualEqual],
            Self::comparison,
            binary,
        )
    }

    // comparison → term ( ( ">" | ">=" | "<" | "<=" ) term )*
    fn comparison(&mut self) -> Result<Expr, ParseError> {
        self.binary_level(
            &[
                Tokentypes::GreaterThan,
                Tokentypes::GreaterThanEqual,
                Tokentypes::LessThan,
                Tokentypes::LessThanEqual,
            ],
            Self::term,
            binary,
        )
    }

    // term → factor ( ( "-" | "+" ) factor )*
    fn term(&mut self) -> Result<Expr, ParseError> {
        self.binary_level(&[Tokentypes::Minus, Tokentypes::Plus], Self::factor, binary)
    }

    // factor → unary ( ( "/" | "*" ) unary )*
    fn factor(&mut self) -> Result<Expr, ParseError> {
        self.binary_level(&[Tokentypes::Slash, Tokentypes::Star], Self::unary, binary)
    }

    // every level above unary has the shape operand ( operator operand )*. the tree built so
    // far becomes the left operand, so each of them groups from the left
    fn binary_level(
        &mut self,
        operators: &[Tokentypes],
        operand: fn(&mut Self) -> Result<Expr, ParseError>,
        node: fn(Box<Expr>, Token, Box<Expr>) -> Expr,
    ) -> Result<Expr, ParseError> {
        let start = self.depth;
        let mut expr = operand(self)?;

        while self.match_types(operators) {
            let operator = self.previous().clone();
            let right = self.right_operand(start, &operator, operand)?;
            expr = node(Box::new(expr), operator, Box::new(right));
        }

        Ok(expr)
    }

    // unary → ( "!" | "-" ) unary | call
    fn unary(&mut self) -> Result<Expr, ParseError> {
        if self.match_types(&[Tokentypes::Not, Tokentypes::Minus]) {
            let operator = self.previous().clone();
            self.nest(&operator)?;
            // calling itself is what lets !!nocap and --10 nest
            let right = self.unary()?;
            return Ok(Expr::Unary {
                operator,
                right: Box::new(right),
            });
        }
        self.call()
    }

    // call      → primary ( "(" arguments? ")" )*
    // arguments → expression ( "," expression )*
    // the loop is what lets a call's result be called in turn: f(1)(2)
    fn call(&mut self) -> Result<Expr, ParseError> {
        let start = self.depth;
        let mut expr = self.primary()?;

        while self.match_types(&[Tokentypes::LeftParen]) {
            let paren = self.previous().clone();
            // a call node sits one level above its callee and above each argument, so its
            // depth is one more than the deepest of them. every argument starts back at this
            // rule's own level, the way a binary operator's right operand does
            let mut deepest = self.depth + 1;
            let mut arguments = Vec::new();
            if !self.check(&Tokentypes::RightParen) {
                loop {
                    self.depth = start;
                    self.nest(&paren)?;
                    arguments.push(self.expression()?);
                    deepest = deepest.max(self.depth);
                    if !self.match_types(&[Tokentypes::Comma]) {
                        break;
                    }
                }
            }
            self.depth = deepest;
            self.check_nesting(&paren)?;
            self.consume(Tokentypes::RightParen, "Expect ')' after arguments.")?;

            expr = Expr::Call {
                callee: Box::new(expr),
                paren,
                arguments,
            };
        }

        Ok(expr)
    }

    // primary → NUM | DEC | STRING | "nocap" | "cap" | "nil" | IDENTIFIER | "(" expression ")"
    fn primary(&mut self) -> Result<Expr, ParseError> {
        let token = self.peek().clone();

        let literal = match (&token.token_type, &token.literal) {
            (Tokentypes::Nil, _) => Literal::Nil,
            (Tokentypes::True | Tokentypes::False, Some(LiteralValue::Boolean(value))) => {
                Literal::Boolean(*value)
            }
            (Tokentypes::String, Some(LiteralValue::String(value))) => {
                Literal::String(value.clone())
            }
            (Tokentypes::Num | Tokentypes::Dec, Some(LiteralValue::Number(value))) => {
                Literal::Number(*value)
            }
            (Tokentypes::Identifier, _) => {
                self.advance();
                return Ok(Expr::Variable(token));
            }
            (Tokentypes::LeftParen, _) => {
                self.advance();
                self.nest(&token)?;
                let expr = self.expression()?;
                self.consume(Tokentypes::RightParen, "Expect ')' after expression.")?;
                return Ok(Expr::Grouping(Box::new(expr)));
            }
            _ => return Err(self.error(&token, "Expect expression.")),
        };

        self.advance();
        Ok(Expr::Literal(literal))
    }

    // ----- nesting: keeps the tree's depth inside max_nesting -----

    // what a binary rule calls for each right operand. the loops never recurse on the left
    // spine, but each operator still sits on top of everything built so far, so 1 + 1 + 1 is a
    // deep tree. the operand starts back at this rule's own level, one below its operator, and
    // whichever side reached further decides the depth. that way (a) + (b) counts as the deeper
    // of the two, while (a + b) + c keeps growing what the group already built
    fn right_operand(
        &mut self,
        start: usize,
        operator: &Token,
        operand: fn(&mut Self) -> Result<Expr, ParseError>,
    ) -> Result<Expr, ParseError> {
        let left_depth = self.depth;
        self.depth = start;
        self.nest(operator)?;
        let right = operand(self)?;
        self.depth = self.depth.max(left_depth + 1);
        self.check_nesting(operator)?;
        Ok(right)
    }

    // one level deeper, for anything that recurses: a group, a unary operand, an assignment,
    // or a call's argument
    fn nest(&mut self, token: &Token) -> Result<(), ParseError> {
        self.depth += 1;
        self.check_nesting(token)
    }

    fn check_nesting(&self, token: &Token) -> Result<(), ParseError> {
        if self.depth > self.max_nesting {
            let message = format!(
                "Expression nested too deeply (limit is {} levels{}).",
                self.max_nesting, self.nesting_note
            );
            return Err(self.error(token, &message));
        }
        Ok(())
    }

    // ----- helpers: the token-level versions of the scanner's character helpers -----

    // the current token, not consumed
    fn peek(&self) -> &Token {
        &self.tokens[self.current]
    }

    // the token just consumed
    fn previous(&self) -> &Token {
        &self.tokens[self.current - 1]
    }

    // whether the next two tokens are the words `we out`, a deal's fallback. they are plain
    // names rather than keywords, so `we` and `out` stay free to use anywhere else; two names
    // in a row can't start a statement, so after a deal's block they can only mean this
    fn we_out_follows(&self) -> bool {
        let word = |offset: usize, text: &str| {
            self.tokens.get(self.current + offset).is_some_and(|token| {
                token.token_type == Tokentypes::Identifier && token.lexeme == text
            })
        };
        word(0, "we") && word(1, "out")
    }

    fn is_at_end(&self) -> bool {
        self.peek().token_type == Tokentypes::Eof
    }

    // consumes the current token; never moves past Eof
    fn advance(&mut self) {
        if !self.is_at_end() {
            self.current += 1;
        }
    }

    // is the current token this type? (never true for Eof)
    fn check(&self, token_type: &Tokentypes) -> bool {
        !self.is_at_end() && &self.peek().token_type == token_type
    }

    // consumes the current token only if it is one of these types; this is what a | in the grammar becomes
    fn match_types(&mut self, types: &[Tokentypes]) -> bool {
        for token_type in types {
            if self.check(token_type) {
                self.advance();
                return true;
            }
        }
        false
    }

    // demands a token of this type, which is where "missing )" style errors come from
    fn consume(&mut self, token_type: Tokentypes, message: &str) -> Result<(), ParseError> {
        if self.check(&token_type) {
            self.advance();
            return Ok(());
        }
        Err(self.error(self.peek(), message))
    }

    // the semicolon that ends a simple statement, named by what it follows
    fn end_statement(&mut self, after: &str) -> Result<(), ParseError> {
        self.consume(Tokentypes::Semicolon, &format!("Expect ';' after {after}."))
    }

    // demands a name and hands back its token
    fn identifier(&mut self, message: &str) -> Result<Token, ParseError> {
        self.consume(Tokentypes::Identifier, message)?;
        Ok(self.previous().clone())
    }

    // skip past the failed statement to the next place a statement can begin: just after a
    // semicolon, or just before a token that starts a statement (`hold`, `locked`, `motion`,
    // `typeshi`, `pause`, `spittin`, `{`) or ends a block (`}`). stopping before `}` is what lets the enclosing
    // block still close.
    // a delimiter already consumed by the failed production is also a recovery boundary
    fn synchronize(&mut self, statement_start: usize) {
        // a statement that failed on its very first token must still move past it, or a
        // stray `}` at the top level would be retried forever
        if self.current == statement_start {
            self.advance();
        }
        if matches!(
            self.previous().token_type,
            Tokentypes::Semicolon | Tokentypes::RightBrace
        ) {
            return;
        }
        while !self.is_at_end() {
            match self.peek().token_type {
                Tokentypes::Hold
                | Tokentypes::Locked
                | Tokentypes::Motion
                | Tokentypes::Typeshi
                | Tokentypes::Pause
                | Tokentypes::Deal
                | Tokentypes::Spittin
                | Tokentypes::LeftBrace
                | Tokentypes::RightBrace => return,
                Tokentypes::Semicolon => {
                    self.advance();
                    return;
                }
                _ => self.advance(),
            }
        }
    }

    // called just after a `{`: consume tokens up to and including its matching `}`, or EOF
    fn skip_to_matching_brace(&mut self) {
        let mut open = 1;
        while open > 0 && !self.is_at_end() {
            match self.peek().token_type {
                Tokentypes::LeftBrace => open += 1,
                Tokentypes::RightBrace => open -= 1,
                _ => {}
            }
            self.advance();
        }
    }

    fn error(&self, token: &Token, message: &str) -> ParseError {
        let location = if token.token_type == Tokentypes::Eof {
            "end".to_string()
        } else {
            format!("'{}'", token.lexeme)
        };
        ParseError {
            message: format!("[line {}] Error at {}: {}", token.line, location, message),
        }
    }
}

// the node for || and &&, which the evaluator short-circuits
fn logical(left: Box<Expr>, operator: Token, right: Box<Expr>) -> Expr {
    Expr::Logical {
        left,
        operator,
        right,
    }
}

// the node for every other two-operand operator
fn binary(left: Box<Expr>, operator: Token, right: Box<Expr>) -> Expr {
    Expr::Binary {
        left,
        operator,
        right,
    }
}
