use std::io::{self, BufRead, Write};

use dosfolio_core::handle_line_with_state;
use dosfolio_core::search::SearchState;

fn main() -> io::Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    let mut search_state = SearchState::default();

    for line in stdin.lock().lines() {
        let line = line?;
        let outcome = handle_line_with_state(&line, &mut search_state, |notif| {
            serde_json::to_writer(&mut out, &notif)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
            out.write_all(b"\n")?;
            out.flush()
        });
        if let Some(response) = outcome.response {
            serde_json::to_writer(&mut out, &response)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
            out.write_all(b"\n")?;
            out.flush()?;
        }
        if outcome.should_exit {
            break;
        }
    }

    Ok(())
}
