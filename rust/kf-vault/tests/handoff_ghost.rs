#![cfg(test)]
use kf_vault::cmd::handoff_pane::{send_confirmed, Io, Res, Timing};

struct Screens(Vec<&'static str>);

impl Io for Screens {
    fn run(&mut self, argv: &[String], _: &[(String, String)]) -> Res<String> {
        if argv.get(2).map(String::as_str) != Some("read") {
            return Ok(String::new());
        }
        if self.0.len() > 1 {
            return Ok(self.0.remove(0).to_string());
        }
        Ok(self.0[0].to_string())
    }
    fn sleep(&mut self, _: f64) {}
}

#[test]
fn a_gray_suggestion_after_enter_counts_as_submitted() {
    let mut io = Screens(vec![
        "❯\u{a0}/clear",
        "❯\u{a0}\x1b[0m\x1b[38;2;95;95;95mrun the tests\x1b[0m",
    ]);
    send_confirmed(&mut io, "herdr", "p1", "/clear", &Timing::default(), false).unwrap();
}
