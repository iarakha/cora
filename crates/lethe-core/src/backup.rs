//! Bookmark backup: a writer and a reader for the Netscape bookmark HTML format that every
//! browser can import and export (`FR-SET-12`). Passwords and cookies are never part of it.

/// One bookmark in a backup file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupItem {
    /// Folder names from the top level down; empty = no folder.
    pub folders: Vec<String>,
    pub title: String,
    pub url: String,
}

const MAX_TITLE_CHARS: usize = 500;
const MAX_FOLDER_CHARS: usize = 200;
const DEFAULT_FOLDER: &str = "Imported";

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&amp;", "&")
}

#[derive(Default)]
struct Folder<'a> {
    links: Vec<&'a BackupItem>,
    folders: Vec<(&'a str, Folder<'a>)>,
}

impl<'a> Folder<'a> {
    fn place(&mut self, path: &'a [String], item: &'a BackupItem) {
        let Some((first, rest)) = path.split_first() else {
            self.links.push(item);
            return;
        };
        let at = match self.folders.iter().position(|(name, _)| name == first) {
            Some(at) => at,
            None => {
                self.folders.push((first, Folder::default()));
                self.folders.len() - 1
            }
        };
        self.folders[at].1.place(rest, item);
    }

    fn write(&self, depth: usize, out: &mut String) {
        let pad = "    ".repeat(depth);
        for item in &self.links {
            out.push_str(&format!(
                "{pad}<DT><A HREF=\"{}\">{}</A>\n",
                escape(&item.url),
                escape(&item.title)
            ));
        }
        for (name, folder) in &self.folders {
            out.push_str(&format!(
                "{pad}<DT><H3>{}</H3>\n{pad}<DL><p>\n",
                escape(name)
            ));
            folder.write(depth + 1, out);
            out.push_str(&format!("{pad}</DL><p>\n"));
        }
    }
}

/// Write the bookmarks as Netscape bookmark HTML, folders inside folders, in first-seen order.
pub fn bookmarks_to_html(items: &[BackupItem]) -> String {
    let mut root = Folder::default();
    for item in items {
        root.place(&item.folders, item);
    }
    let mut out = String::from(
        "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n\
         <!-- This is an automatically generated file. -->\n\
         <META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n\
         <TITLE>Bookmarks</TITLE>\n\
         <H1>Bookmarks</H1>\n\
         <DL><p>\n",
    );
    root.write(1, &mut out);
    out.push_str("</DL><p>\n");
    out
}

fn attribute(tag: &str, lower_tag: &str, name: &str) -> Option<String> {
    let key = format!("{name}=");
    let at = lower_tag.find(&key)? + key.len();
    let rest = tag.get(at..)?;
    let quote = rest.chars().next()?;
    if quote == '"' || quote == '\'' {
        let inner = &rest[1..];
        let end = inner.find(quote)?;
        Some(unescape(&inner[..end]))
    } else {
        let end = rest
            .find(|c: char| c.is_whitespace() || c == '>')
            .unwrap_or(rest.len());
        Some(unescape(&rest[..end]))
    }
}

enum Capture {
    Nothing,
    Folder,
    Link(String),
}

/// Read bookmarks from Netscape bookmark HTML. Only `http` and `https` links are kept; a link
/// keeps its folders, or goes to `Imported` when it has none. A browser's toolbar folder counts
/// as the top level.
pub fn parse_bookmarks_html(html: &str) -> Vec<BackupItem> {
    let mut items = Vec::new();
    let mut stack: Vec<String> = Vec::new();
    let mut pending_folder: Option<String> = None;
    let mut capture = Capture::Nothing;
    let mut toolbar = false;
    let mut text = String::new();
    let mut rest = html;
    while let Some(lt) = rest.find('<') {
        if !matches!(capture, Capture::Nothing) {
            text.push_str(&rest[..lt]);
        }
        rest = &rest[lt + 1..];
        let Some(gt) = rest.find('>') else { break };
        let tag = &rest[..gt];
        rest = &rest[gt + 1..];
        let lower = tag.trim().to_ascii_lowercase();
        let closing = lower.starts_with('/');
        let name = lower
            .trim_start_matches('/')
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("");
        match (closing, name) {
            (false, "h3") => {
                toolbar = lower.contains("personal_toolbar_folder=\"true\"");
                capture = Capture::Folder;
                text.clear();
            }
            (true, "h3") => {
                if matches!(capture, Capture::Folder) {
                    let name = if std::mem::take(&mut toolbar) {
                        String::new()
                    } else {
                        unescape(text.trim())
                    };
                    pending_folder = Some(name);
                }
                capture = Capture::Nothing;
            }
            (false, "dl") => stack.push(pending_folder.take().unwrap_or_default()),
            (true, "dl") => {
                stack.pop();
            }
            (false, "a") => {
                if let Some(href) = attribute(tag.trim(), &lower, "href") {
                    capture = Capture::Link(href);
                    text.clear();
                }
            }
            (true, "a") => {
                if let Capture::Link(href) = std::mem::replace(&mut capture, Capture::Nothing) {
                    let url = href.trim().to_owned();
                    let scheme = url.to_ascii_lowercase();
                    if scheme.starts_with("http://") || scheme.starts_with("https://") {
                        let mut folders: Vec<String> = stack
                            .iter()
                            .filter(|f| !f.is_empty())
                            .map(|f| f.chars().take(MAX_FOLDER_CHARS).collect())
                            .collect();
                        if folders.is_empty() {
                            folders.push(DEFAULT_FOLDER.to_owned());
                        }
                        let title = unescape(text.trim());
                        let title = if title.is_empty() { url.clone() } else { title };
                        items.push(BackupItem {
                            folders,
                            title: title.chars().take(MAX_TITLE_CHARS).collect(),
                            url,
                        });
                    }
                }
            }
            _ => {}
        }
    }
    items
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn item(folder: &str, title: &str, url: &str) -> BackupItem {
        BackupItem {
            folders: folder.split('/').map(str::to_owned).collect(),
            title: title.into(),
            url: url.into(),
        }
    }

    #[test]
    fn export_then_import_keeps_folders_titles_and_urls() {
        let items = vec![
            item("Work", "Docs & <Notes>", "https://example.com/a?x=1&y=2"),
            item("Reading", "Quote \"quoted\"", "https://example.org/"),
            item("Work", "Second", "http://example.net/two"),
            item("Work/Api", "Nested", "https://example.net/nested"),
        ];
        let html = bookmarks_to_html(&items);
        assert!(html.starts_with("<!DOCTYPE NETSCAPE-Bookmark-file-1>"));
        let back = parse_bookmarks_html(&html);
        assert_eq!(back.len(), 4);
        assert_eq!(back[2], items[3]);
        // Grouped by folder in first-seen order, so Work comes first with both its links.
        assert_eq!(back[0], items[0]);
        assert_eq!(back[1], items[2]);
        assert_eq!(back[3], items[1]);
    }

    #[test]
    fn reads_other_browsers_exports() {
        let html = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
<DL><p>
<DT><A HREF="https://top.example/" ADD_DATE="1">Top level</A>
<DT><H3 ADD_DATE="1">Outer</H3>
<DL><p>
  <DT><H3>Inner</H3>
  <DL><p>
    <DT><a href='https://inner.example/'>Inner link</a>
  </DL><p>
  <DT><A HREF="https://outer.example/">Outer link</A>
  <DT><A HREF="javascript:alert(1)">Script</A>
  <DT><A HREF="file:///etc/passwd">Local</A>
</DL><p>
</DL><p>"#;
        let items = parse_bookmarks_html(html);
        assert_eq!(
            items,
            vec![
                item("Imported", "Top level", "https://top.example/"),
                item("Outer/Inner", "Inner link", "https://inner.example/"),
                item("Outer", "Outer link", "https://outer.example/"),
            ]
        );
    }

    #[test]
    fn garbage_and_empty_input_give_nothing() {
        assert!(parse_bookmarks_html("").is_empty());
        assert!(parse_bookmarks_html("<html><body>nothing here").is_empty());
        assert!(parse_bookmarks_html("<A HREF=\"https://x.example/\">unclosed").is_empty());
    }

    #[test]
    fn empty_titles_fall_back_to_the_url() {
        let html = "<DL><DT><A HREF=\"https://x.example/\"></A></DL>";
        let items = parse_bookmarks_html(html);
        assert_eq!(items[0].title, "https://x.example/");
    }
}
