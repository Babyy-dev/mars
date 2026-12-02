use std::io::{self, Write};

use env_logger::fmt::Formatter;
use log::{Level, Record};

#[must_use]
fn workflow_data(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '%' => escaped.push_str("%25"),
            '\r' => escaped.push_str("%0D"),
            '\n' => escaped.push_str("%0A"),
            other => escaped.push(other),
        }
    }
    escaped
}

pub(crate) fn annotated(out: &mut Formatter, record: &Record<'_>) -> io::Result<()> {
    let message = workflow_data(&record.args().to_string());
    match record.level() {
        Level::Error => writeln!(out, "::error::{message}"),
        Level::Warn => writeln!(out, "::warning::{message}"),
        Level::Info | Level::Debug | Level::Trace => writeln!(out, "{message}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_break_in_a_message_cannot_start_another_workflow_command() {
        assert_eq!(
            workflow_data("walls/a\n::error::x\r100%.png"),
            "walls/a%0A::error::x%0D100%25.png"
        );
    }
}
