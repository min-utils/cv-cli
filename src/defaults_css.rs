pub const RED: &str = "\x1b[0;31m";
pub const GREEN: &str = "\x1b[0;32m";
pub const YELLOW: &str = "\x1b[1;33m";
pub const BLUE: &str = "\x1b[0;34m";
pub const NC: &str = "\x1b[0m";

pub const DEFAULT_PDF_CSS: &str = r#"/* cv-cli default PDF style */
@page {
  size: A4;
  margin: 2cm;
}

body {
  font-family: Georgia, "Times New Roman", serif;
  font-size: 12pt;
  line-height: 1.6;
  color: #1a1a1a;
}

h1 { font-size: 2em; margin-top: 1.5em; margin-bottom: 0.5em; page-break-before: always; }
h1:first-child { page-break-before: avoid; }
h2 { font-size: 1.5em; margin-top: 1.2em; margin-bottom: 0.4em; }
h3 { font-size: 1.25em; margin-top: 1em; margin-bottom: 0.3em; }

p { margin: 0.5em 0; }

pre {
  background: #f5f5f5;
  padding: 0.8em;
  border: 1px solid #ddd;
  border-radius: 3px;
  font-family: "Fira Code", "Cascadia Code", Consolas, monospace;
  font-size: 0.9em;
  page-break-inside: avoid;
  overflow-x: auto;
}

code {
  font-family: "Fira Code", "Cascadia Code", Consolas, monospace;
  font-size: 0.9em;
  background: #f5f5f5;
  padding: 0.15em 0.3em;
  border-radius: 2px;
}

pre code { background: none; padding: 0; }

table {
  width: 100%;
  border-collapse: collapse;
  margin: 1em 0;
  page-break-inside: avoid;
}

th, td {
  border: 1px solid #ccc;
  padding: 0.5em;
  text-align: left;
}

th { background: #f0f0f0; font-weight: bold; }

blockquote {
  margin: 0.5em 0;
  padding: 0 1em;
  border-left: 4px solid #ccc;
  color: #555;
}

img { max-width: 100%; height: auto; }

a { color: #0366d6; text-decoration: none; }
"#;

pub const DEFAULT_HTML_CSS: &str = r#"/* cv-cli default HTML style */
body {
  font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Helvetica, Arial, sans-serif;
  font-size: 16px;
  line-height: 1.6;
  color: #1a1a1a;
  max-width: 800px;
  margin: 2em auto;
  padding: 0 1em;
  background: #fff;
}

h1 { font-size: 2em; margin-top: 1.5em; margin-bottom: 0.5em; border-bottom: 1px solid #eee; padding-bottom: 0.3em; }
h2 { font-size: 1.5em; margin-top: 1.2em; margin-bottom: 0.4em; }
h3 { font-size: 1.25em; margin-top: 1em; margin-bottom: 0.3em; }

p { margin: 0.5em 0; }

pre {
  background: #f6f8fa;
  padding: 1em;
  border: 1px solid #e1e4e8;
  border-radius: 6px;
  font-family: "SF Mono", "Fira Code", Consolas, monospace;
  font-size: 0.85em;
  overflow-x: auto;
}

code {
  font-family: "SF Mono", "Fira Code", Consolas, monospace;
  font-size: 0.85em;
  background: #f6f8fa;
  padding: 0.2em 0.4em;
  border-radius: 3px;
}

pre code { background: none; padding: 0; }

table {
  width: 100%;
  border-collapse: collapse;
  margin: 1em 0;
  display: block;
  overflow-x: auto;
}

th, td {
  border: 1px solid #dfe2e5;
  padding: 0.5em;
  text-align: left;
}

th { background: #f6f8fa; font-weight: 600; }

tr:nth-child(even) { background: #fafbfc; }

blockquote {
  margin: 0.5em 0;
  padding: 0 1em;
  border-left: 4px solid #dfe2e5;
  color: #6a737d;
}

img { max-width: 100%; height: auto; }

a { color: #0366d6; text-decoration: none; }
a:hover { text-decoration: underline; }

ul, ol { padding-left: 2em; }

hr { border: none; border-top: 1px solid #eee; margin: 2em 0; }
"#;

pub const DEFAULT_DOCX2HTML_CSS: &str = r#"/* cv-cli default docx-to-HTML style */
body {
  font-family: Calibri, "Segoe UI", Arial, sans-serif;
  font-size: 11pt;
  line-height: 1.5;
  color: #222;
  max-width: 900px;
  margin: 2em auto;
  padding: 0 1em;
}

h1 { font-size: 2em; margin-top: 1.5em; margin-bottom: 0.3em; }
h2 { font-size: 1.5em; margin-top: 1.3em; margin-bottom: 0.3em; }
h3 { font-size: 1.25em; margin-top: 1.1em; margin-bottom: 0.3em; }

p { margin: 0.3em 0; }

table {
  width: 100%;
  border-collapse: collapse;
  margin: 0.5em 0;
}

th, td {
  border: 1px solid #999;
  padding: 0.3em 0.5em;
  text-align: left;
  vertical-align: top;
}

th { background: #eaeaea; font-weight: bold; }

tr:nth-child(even) { background: #f5f5f5; }

pre {
  background: #f5f5f5;
  padding: 0.5em;
  border: 1px solid #ccc;
  font-family: Consolas, "Courier New", monospace;
  font-size: 9pt;
  overflow-x: auto;
}

code {
  font-family: Consolas, "Courier New", monospace;
  font-size: 0.9em;
  background: #f4f4f4;
  padding: 0.1em 0.3em;
}

pre code { background: none; padding: 0; }

blockquote {
  margin: 0.3em 0;
  padding: 0 0.8em;
  border-left: 3px solid #bbb;
  color: #555;
}

ol, ul { padding-left: 2em; }

img { max-width: 100%; height: auto; }

a { color: #0563c1; text-decoration: underline; }
"#;

pub const BUNDLED_HTML_CSS: &str = include_str!("converters/style.html.css");
