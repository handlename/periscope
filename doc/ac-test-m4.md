# M4 manual check

This file exists only for a throwaway pull request that checks review
submission, replies, reactions and questions in periscope.

fn retry(times: u32) -> u32 {
    let mut left = times;
    while left > 0 {
        left -= 1;
    }
    left
}
