use crate::util::helper;

pub fn run_b() -> i32 {
    let y = helper(2);
    y + helper(3)
}
