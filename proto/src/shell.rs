//! A background shell's output file, as its result names it.

/// The output file a background shell's result names ("… Output is being written to:
/// /tmp/claude-1000/…/tasks/b1.output. You will be notified …").
pub fn output_file(result: &str) -> Option<&str> {
    let (_, after) = result.split_once("Output is being written to: ")?;
    let file = after.split_whitespace().next()?.trim_end_matches('.');
    file.ends_with(".output").then_some(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_file_of_a_started_or_moved_shell() {
        let started = "Command running in background with ID: b1. Output is being written to: \
            /tmp/claude-1000/-x/s/tasks/b1.output";
        assert_eq!(
            output_file(started),
            Some("/tmp/claude-1000/-x/s/tasks/b1.output")
        );
        let moved = "Command did not complete within its 600s timeout and was moved to the \
            background (ID: b2). Output is being written to: /tmp/claude-1000/t/b2.output. \
            You will be notified when it completes.";
        assert_eq!(output_file(moved), Some("/tmp/claude-1000/t/b2.output"));
        assert_eq!(
            output_file("Background command \"x\" completed (exit code 0)"),
            None
        );
    }
}
