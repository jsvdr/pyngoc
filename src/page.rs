//! Server-rendered page: the browser sends a form, the server sends HTML.
//!
//! There is no JavaScript. Every panel is filled here, and every piece of
//! user text goes through `escape` before it reaches the document.

use crate::codegen::{ObjectCode, PanelRow};
use crate::ir::IrRow;

const TEMPLATE: &str = include_str!("../web/index.html");

/// The program shown the first time the page is opened.
pub const DEFAULT_SOURCE: &str = "{
    int a = 1;
    int b = 2;
    int c = a @ b;
    print ( c );
}";

/// Which phases the user has asked to see. It travels in two hidden fields,
/// so the server can rebuild the same page without keeping any state.
#[derive(Clone, Copy, Default)]
pub struct Shown {
    pub tokens: bool,
    pub ir: bool,
    pub object: bool,
    pub analysis: Option<Phase>,
}

/// Parser and Semantic share one panel: the last one clicked wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Parser,
    Semantic,
}

impl Shown {
    /// Read the hidden fields. Anything that is not a known panel is ignored.
    pub fn from_fields(panels: &str, analysis: &str) -> Self {
        let mut shown = Shown::default();

        for panel in panels.split(',') {
            match panel {
                "tokens" => shown.tokens = true,
                "ir" => shown.ir = true,
                "object" => shown.object = true,
                _ => {}
            }
        }

        shown.analysis = match analysis {
            "parser" => Some(Phase::Parser),
            "semantic" => Some(Phase::Semantic),
            _ => None,
        };

        shown
    }

    /// Add the panel of the button that was pressed.
    pub fn apply(&mut self, action: &str) {
        match action {
            "tokens" => self.tokens = true,
            "parser" => self.analysis = Some(Phase::Parser),
            "semantic" => self.analysis = Some(Phase::Semantic),
            "ir" => self.ir = true,
            "object" => self.object = true,
            _ => {}
        }
    }

    pub fn panels_field(self) -> String {
        let mut panels = Vec::new();

        if self.tokens {
            panels.push("tokens");
        }
        if self.ir {
            panels.push("ir");
        }
        if self.object {
            panels.push("object");
        }

        panels.join(",")
    }

    pub fn analysis_field(self) -> &'static str {
        match self.analysis {
            Some(Phase::Parser) => "parser",
            Some(Phase::Semantic) => "semantic",
            None => "",
        }
    }
}

/// Everything the template needs to draw one page.
#[derive(Default)]
pub struct Report {
    pub source: String,
    pub shown: Shown,
    pub tokens: Vec<String>,
    pub analysis: Option<Analysis>,
    pub ir: Option<Ir>,
    pub object: Option<ObjectCode>,
}

pub struct Analysis {
    pub ok: bool,
    pub lines: Vec<String>,
}

pub struct Ir {
    pub rows: Vec<IrRow>,
    pub message: String,
    pub errors: Vec<String>,
}

impl Report {
    pub fn new(source: &str) -> Self {
        Report {
            source: source.to_string(),
            ..Report::default()
        }
    }

    /// A page whose only content is one error, used for malformed requests.
    pub fn error(source: &str, message: &str) -> Self {
        let mut report = Report::new(source);

        report.analysis = Some(Analysis {
            ok: false,
            lines: vec![message.to_string()],
        });

        report
    }
}

pub fn render(report: &Report) -> String {
    let tokens = report.tokens.join("\n");

    let (analysis_class, analysis_text) = match &report.analysis {
        Some(analysis) => (
            if analysis.ok { "ok" } else { "error" },
            analysis.lines.join("\n"),
        ),
        None => ("", String::new()),
    };

    let object = report.object.as_ref();
    let object_error = match object {
        Some(object) if !object.ok => object.errors.join("\n"),
        _ => String::new(),
    };

    let values = [
        ("PANELS", escape(&report.shown.panels_field())),
        ("ANALYSIS", escape(report.shown.analysis_field())),
        ("SOURCE", escape(&report.source)),
        ("TOKENS", escape(&tokens)),
        ("ANALYSIS_CLASS", analysis_class.to_string()),
        ("ANALYSIS_TEXT", escape(&analysis_text)),
        ("IR_ROWS", ir_rows(report.ir.as_ref())),
        ("OBJECT_ERROR", escape(&object_error)),
        (
            "DATA_ROWS",
            object_rows(object.map(|object| object.data.as_slice()).unwrap_or(&[])),
        ),
        (
            "CODE_ROWS",
            object_rows(object.map(|object| object.code.as_slice()).unwrap_or(&[])),
        ),
    ];

    fill(TEMPLATE, &values)
}

/// HTML-escape text that came from the user or from the compiler.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());

    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(character),
        }
    }

    escaped
}

/// Replace every `{{NAME}}` once. Values are inserted as they are, so user
/// text that happens to contain `{{NAME}}` is never expanded again.
fn fill(template: &str, values: &[(&str, String)]) -> String {
    let mut output = String::with_capacity(template.len());
    let mut rest = template;

    while let Some(start) = rest.find("{{") {
        output.push_str(&rest[..start]);

        let after = &rest[start + 2..];

        let Some(end) = after.find("}}") else {
            output.push_str(&rest[start..]);
            return output;
        };

        let name = &after[..end];

        match values.iter().find(|(key, _)| *key == name) {
            Some((_, value)) => output.push_str(value),
            None => {
                output.push_str("{{");
                output.push_str(name);
                output.push_str("}}");
            }
        }

        rest = &after[end + 2..];
    }

    output.push_str(rest);
    output
}

fn ir_rows(ir: Option<&Ir>) -> String {
    let Some(ir) = ir else {
        return String::new();
    };

    let mut rows = String::new();

    if !ir.errors.is_empty() {
        for error in &ir.errors {
            rows.push_str(&format!(
                "<tr><td colspan=\"3\">{}</td></tr>",
                escape(error)
            ));
        }

        return rows;
    }

    if !ir.message.is_empty() {
        rows.push_str(&format!(
            "<tr><td colspan=\"3\">{}</td></tr>",
            escape(&ir.message)
        ));

        return rows;
    }

    for (name, operator, attribute) in &ir.rows {
        // An all-empty row separates sections in the IR table.
        let class = if name.is_empty() && operator.is_empty() && attribute.is_empty() {
            " class=\"separator\""
        } else {
            ""
        };

        rows.push_str(&format!(
            "<tr{class}><td>{}</td><td>{}</td><td>{}</td></tr>",
            escape(name),
            escape(operator),
            escape(attribute)
        ));
    }

    rows
}

fn object_rows(rows: &[PanelRow]) -> String {
    let mut html = String::new();

    for row in rows {
        html.push_str(&format!(
            "<tr title=\"{}\"><td>{}</td><td>{}</td><td>{}</td></tr>",
            escape(&row.text),
            escape(&row.address),
            escape(&row.content),
            escape(&row.hex)
        ));
    }

    html
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_text_is_escaped() {
        assert_eq!(
            escape("<a href=\"x\">'&'</a>"),
            "&lt;a href=&quot;x&quot;&gt;&#39;&amp;&#39;&lt;/a&gt;"
        );
    }

    #[test]
    fn a_value_is_not_expanded_twice() {
        let values = [("A", "{{B}}".to_string()), ("B", "expanded".to_string())];

        assert_eq!(fill("{{A}}", &values), "{{B}}");
    }

    #[test]
    fn the_rendered_page_has_no_placeholders_left() {
        let page = render(&Report::new("int a = 1;"));

        assert!(!page.contains("{{"));
        assert!(page.contains("int a = 1;"));
        assert!(!page.contains("<script"));
    }
}
