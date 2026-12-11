//! Named spans of the UI thread's work, summed per frame, for the frame
//! time harness (`perf_tests`). Outside the tests a span is nothing: the
//! app built for use measures nothing and keeps nothing.

#[cfg(test)]
thread_local! {
    static SPANS: std::cell::RefCell<Vec<(&'static str, f64)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Times from its making to its drop under its name (in the tests).
#[cfg(test)]
pub struct Span {
    name: &'static str,
    start: web_time::Instant,
}

/// Nothing: spans are measured in the tests only.
#[cfg(not(test))]
pub struct Span;

#[cfg(test)]
pub fn span(name: &'static str) -> Span {
    Span { name, start: web_time::Instant::now() }
}

#[cfg(not(test))]
#[inline(always)]
pub fn span(_name: &'static str) -> Span {
    Span
}

/// Ends nothing (so a span can be ended early with `drop` alike).
#[cfg(not(test))]
impl Drop for Span {
    #[inline(always)]
    fn drop(&mut self) {}
}

#[cfg(test)]
impl Drop for Span {
    fn drop(&mut self) {
        let ms = self.start.elapsed().as_secs_f64() * 1000.0;
        SPANS.with(|s| s.borrow_mut().push((self.name, ms)));
    }
}

/// The spans since the last take, summed by name, in the order they first
/// ended.
#[cfg(test)]
pub fn take() -> Vec<(&'static str, f64)> {
    let spans = SPANS.with(|s| std::mem::take(&mut *s.borrow_mut()));
    let mut summed: Vec<(&'static str, f64)> = Vec::new();
    for (name, ms) in spans {
        match summed.iter_mut().find(|(n, _)| *n == name) {
            Some(e) => e.1 += ms,
            None => summed.push((name, ms)),
        }
    }
    summed
}
