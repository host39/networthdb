use crate::text::pattern;

/// Cuts the text to the lines that matter, drops characters no reader needs and removes the
/// headings in `drop`. Bank notices around the numbers would otherwise be read as transactions.
pub fn clean(raw: &str, trim_end: &[&str], drop: &[&str]) -> String {
    remove(&sanitize(&trim(raw, "", trim_end)), drop)
}

/// The lines from the first one with `start` to the last one with a marker of `end`. A missing
/// marker cuts nothing.
pub fn trim(raw: &str, start: &str, end: &[&str]) -> String {
    let lines: Vec<&str> = raw.split('\n').collect();
    let first = if start.is_empty() {
        0
    } else {
        lines
            .iter()
            .position(|line| line.contains(start))
            .unwrap_or(0)
    };
    let is_end = |line: &&str| end.iter().any(|marker| line.contains(marker));
    let last = match lines[first..].iter().rposition(is_end) {
        Some(last) => first + last + 1,
        None if lines.iter().any(is_end) => return String::new(),
        None => lines.len(),
    };
    lines[first..last].join("\n")
}

pub fn sanitize(raw: &str) -> String {
    pattern!(r"[^A-Za-z0-9 \n\r.,/\-:()%&@#*+=<>|_$]")
        .replace_all(raw, " ")
        .split('\n')
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn remove(text: &str, markers: &[&str]) -> String {
    if markers.is_empty() {
        return text.to_owned();
    }
    let mut result = text.to_owned();
    for marker in markers {
        result = result.replace(marker, "");
    }
    result
        .split('\n')
        .filter(|line| !line.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_lines_between_the_markers() {
        let raw = "notice\nInvoice No\n10.00\tpaid\nEnd\nmore\nEnd\nfooter";
        assert_eq!(
            trim(raw, "Invoice", &["End"]),
            "Invoice No\n10.00\tpaid\nEnd\nmore\nEnd"
        );
        assert_eq!(trim(raw, "missing", &["absent"]), raw);
        assert_eq!(trim("End\nInvoice", "Invoice", &["End"]), "");
        assert_eq!(
            clean(raw, &["End"], &["Invoice No", "notice"]),
            "10.00 paid\nEnd\nmore\nEnd"
        );
    }

    #[test]
    fn replaces_other_characters_with_spaces() {
        assert_eq!(sanitize("₹1,200.00  \nMonth’s"), " 1,200.00\nMonth s");
    }
}
