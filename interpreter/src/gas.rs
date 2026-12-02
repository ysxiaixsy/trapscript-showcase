// how many steps a program gets when it never says otherwise. big enough that a real program
// never notices it, small enough that a loop that never ends stops on its own in about a
// second, well inside the test harness's 15-second limit
pub const DEFAULT_TANK: u64 = 20_000_000;

// every program runs on one tank of steps: each statement, each spin condition check, and each
// call burns one. the whole program shares it, so loops one after another, nested loops, and
// recursion all draw from the same tank, and none of them can outlast it
pub struct Gas {
    // steps still in the tank, or None when the program chose to run without a limit
    left: Option<u64>,
    // how big the tank was when it was filled, for the message when it runs dry
    size: Option<u64>,
    // the line of the gas() call that set the tank, once one has
    set_on: Option<usize>,
    // steps burned since the tank was filled, counted even when there is no limit
    used: u64,
}

impl Gas {
    pub fn new() -> Self {
        Self {
            left: Some(DEFAULT_TANK),
            size: Some(DEFAULT_TANK),
            set_on: None,
            used: 0,
        }
    }

    // one step. an empty tank is an error rather than a stop that looks like success, so a
    // program that ran out can never be mistaken for one that finished
    pub fn burn(&mut self) -> Result<(), String> {
        match self.left {
            None => {
                self.used = self.used.saturating_add(1);
                Ok(())
            }
            Some(0) => {
                let size = self.size.unwrap_or(0);
                let unit = if size == 1 { "step" } else { "steps" };
                Err(format!("Out of gas ({size} {unit})."))
            }
            Some(left) => {
                self.left = Some(left - 1);
                self.used += 1;
                Ok(())
            }
        }
    }

    // fills the tank with exactly `size` steps from here on, or takes the limit away with None.
    // only once: if a second call could refill it, a loop that set its gas on every pass would
    // never run out, which is the one thing gas exists to stop
    pub fn set(&mut self, size: Option<u64>, line: usize) -> Result<(), String> {
        if let Some(first) = self.set_on {
            return Err(format!("Gas was already set on line {first}."));
        }
        self.left = size;
        self.size = size;
        self.set_on = Some(line);
        self.used = 0;
        Ok(())
    }

    // the steps still in the tank, or None when there is no limit
    pub fn left(&self) -> Option<u64> {
        self.left
    }

    // how big the tank was when it was filled, or None when there is no limit
    pub fn size(&self) -> Option<u64> {
        self.size
    }

    // the steps burned since the tank was filled. never more than its size: the step that
    // finds the tank empty is refused, not burned
    pub fn used(&self) -> u64 {
        self.used
    }
}
