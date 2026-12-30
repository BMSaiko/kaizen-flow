const GUARD: &str = " || exit 1";

#[derive(Default)]
struct Scan {
    points: Vec<(usize, usize)>,
    commands: Vec<(usize, usize)>,
    word: String,
    words: usize,
    is_cd: bool,
    chained: bool,
    depth: usize,
    start: usize,
    end: usize,
}

impl Scan {
    fn close_word(&mut self) {
        if self.word.is_empty() {
            return;
        }
        if self.words == 0 {
            self.is_cd = self.word == "cd";
        }
        self.words += 1;
        self.word.clear();
    }

    fn push(&mut self, c: char, start: usize, end: usize) {
        if self.words == 0 && self.word.is_empty() {
            self.start = start;
        }
        self.word.push(c);
        self.end = end;
    }

    fn close_command(&mut self, guardable: bool, chains_next: bool) {
        self.close_word();
        if self.words > 0 {
            self.commands.push((self.start, self.end));
        }
        if guardable && self.is_cd && !self.chained && self.depth == 0 {
            self.points.push((self.start, self.end));
        }
        if self.words > 0 || chains_next {
            self.chained = chains_next;
        }
        self.words = 0;
        self.is_cd = false;
    }
}

fn quoted_end(bytes: &[u8], open: usize) -> Option<usize> {
    let quote = bytes[open];
    let mut i = open + 1;
    while i < bytes.len() {
        if bytes[i] == b'\\' && quote != b'\'' {
            i += 2;
            continue;
        }
        if bytes[i] == quote {
            return Some(i + 1);
        }
        i += 1;
    }
    None
}

fn heredoc(command: &str, start: usize) -> Option<(String, usize)> {
    let rest = &command[start..];
    let body = rest
        .strip_prefix('-')
        .unwrap_or(rest)
        .trim_start_matches([' ', '\t']);
    let name = body.trim_start_matches(['\'', '"', '\\']);
    let word: String = name
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if word.is_empty() {
        return None;
    }
    let mut end = command.len() - name.len() + word.len();
    if command[end..].starts_with(['\'', '"']) {
        end += 1;
    }
    Some((word, end))
}

fn skip_bodies(command: &str, mut i: usize, pending: &mut Vec<String>) -> Option<usize> {
    for delimiter in pending.drain(..) {
        loop {
            if i >= command.len() {
                return None;
            }
            let line_end = command[i..].find('\n').map_or(command.len(), |n| i + n);
            let found = command[i..line_end].trim() == delimiter;
            i = line_end + 1;
            if found {
                break;
            }
        }
    }
    Some(i.min(command.len()))
}

pub fn without_heredoc_bodies(command: &str) -> String {
    let bytes = command.as_bytes();
    let mut kept = String::with_capacity(command.len());
    let mut pending: Vec<String> = Vec::new();
    let (mut from, mut i) = (0, 0);
    while i < bytes.len() {
        match bytes[i] {
            b'\'' | b'"' => i = quoted_end(bytes, i).unwrap_or(bytes.len()),
            b'\\' => i += 2,
            b'<' if bytes[i..].starts_with(b"<<<") => i += 3,
            b'<' if bytes.get(i + 1) == Some(&b'<') => match heredoc(command, i + 2) {
                Some((word, end)) => {
                    pending.push(word);
                    i = end;
                }
                None => i += 2,
            },
            b'\n' if !pending.is_empty() => {
                i += 1;
                kept.push_str(&command[from..i]);
                i = skip_bodies(command, i, &mut pending).unwrap_or(command.len());
                from = i;
            }
            _ => i += 1,
        }
    }
    kept.push_str(&command[from.min(command.len())..]);
    kept
}

fn scan(command: &str) -> Option<Scan> {
    let bytes = command.as_bytes();
    let mut scan = Scan::default();
    let mut pending: Vec<String> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let c = command[i..].chars().next()?;
        let next = bytes.get(i + 1).copied();
        match c {
            '\'' | '"' | '`' => {
                let end = quoted_end(bytes, i)?;
                scan.push('q', i, end);
                i = end;
                continue;
            }
            '\\' => {
                let escaped = command[i + 1..].chars().next()?;
                let start = i;
                i += 1 + escaped.len_utf8();
                if escaped != '\n' {
                    scan.push('e', start, i);
                }
                continue;
            }
            '#' if scan.word.is_empty() => {
                i = command[i..].find('\n').map_or(command.len(), |n| i + n);
                continue;
            }
            '<' if next == Some(b'<') && bytes.get(i + 2) != Some(&b'<') => {
                let (word, end) = heredoc(command, i + 2)?;
                pending.push(word);
                scan.close_word();
                scan.end = end;
                i = end;
                continue;
            }
            ' ' | '\t' | '\r' => scan.close_word(),
            '\n' => {
                let chains = scan.chained && scan.words == 0 && scan.word.is_empty();
                scan.close_command(true, chains);
                i = skip_bodies(command, i + 1, &mut pending)?;
                continue;
            }
            ';' => {
                if next == Some(b';') {
                    return None;
                }
                scan.close_command(true, false);
            }
            '&' if i > 0 && matches!(bytes[i - 1], b'>' | b'<') => scan.push(c, i, i + 1),
            '&' if next == Some(b'>') => scan.push(c, i, i + 1),
            '&' | '|' => {
                let double = next == Some(c as u8);
                scan.close_command(false, double || c == '|');
                if double {
                    i += 1;
                }
            }
            '(' => {
                scan.close_command(false, false);
                scan.depth += 1;
            }
            ')' => {
                scan.close_command(false, false);
                scan.depth = scan.depth.checked_sub(1)?;
                scan.words = 1;
            }
            _ => scan.push(c, i, i + c.len_utf8()),
        }
        i += c.len_utf8();
    }
    scan.close_command(false, false);
    (scan.depth == 0 && pending.is_empty()).then_some(scan)
}

fn unguarded_cds(command: &str) -> Option<Vec<(usize, usize)>> {
    scan(command)
        .map(|s| s.points)
        .filter(|points| !points.is_empty())
}

pub fn command_text(command: &str, wanted: impl Fn(&str) -> bool) -> Option<&str> {
    let (start, end) = scan(command)?
        .commands
        .into_iter()
        .find(|(start, end)| wanted(&command[*start..*end]))?;
    let text = &command[start..end];
    Some(if text.contains("<<") {
        &command[start..]
    } else {
        text
    })
}

pub fn guard_cd(command: &str) -> Option<String> {
    let mut out = command.to_string();
    for (_, end) in unguarded_cds(command)?.iter().rev() {
        out.insert_str(*end, GUARD);
    }
    Some(out)
}

pub fn guarded_cds(command: &str) -> Option<String> {
    let mut lines: Vec<String> = Vec::new();
    for (start, end) in unguarded_cds(command)? {
        let line = format!("{}{GUARD}", &command[start..end]);
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    Some(lines.join("\n"))
}
