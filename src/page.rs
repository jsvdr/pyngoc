//! Server-rendered page: the browser sends a form, the server sends HTML.
//!
//! There is no JavaScript. Every panel is filled here, and every piece of
//! user text goes through `escape` before it reaches the document.

use crate::VERSION;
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

/// A ready-to-load program offered by the links in the header.
pub struct Example {
    pub slug: &'static str,
    pub title: &'static str,
    pub source: &'static str,
}

/// The examples are real files, so `pyngo build examples/loop.pyn` and the
/// button that loads it can never disagree.
pub const EXAMPLES: &[Example] = &[
    Example {
        slug: "default",
        title: "default",
        source: DEFAULT_SOURCE,
    },
    Example {
        slug: "loop",
        title: "while loop",
        source: include_str!("../examples/loop.pyn"),
    },
    Example {
        slug: "if",
        title: "if",
        source: include_str!("../examples/if.pyn"),
    },
    Example {
        slug: "type-error",
        title: "type error",
        source: include_str!("../examples/type-error.pyn"),
    },
];

/// Look up an example by the `?example=` slug used in the header links.
pub fn example(slug: &str) -> Option<&'static str> {
    EXAMPLES
        .iter()
        .find(|example| example.slug == slug)
        .map(|example| example.source)
}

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
            // Run all: every panel opens and the deepest analysis wins.
            "all" => {
                self.tokens = true;
                self.ir = true;
                self.object = true;
                self.analysis = Some(Phase::Semantic);
            }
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

    let (analysis_class, analysis_text, badge_class, badge_text) = match &report.analysis {
        Some(analysis) if analysis.ok => ("ok", analysis.lines.join("\n"), "badge badge-ok", "OK"),
        Some(analysis) => (
            "error",
            analysis.lines.join("\n"),
            "badge badge-error",
            "ERROR",
        ),
        None => ("", String::new(), "badge badge-idle", "NOT RUN"),
    };

    let object = report.object.as_ref();
    let object_error = match object {
        Some(object) if !object.ok => object.errors.join("\n"),
        _ => String::new(),
    };

    let tokens_meta = if report.shown.tokens {
        count(report.tokens.len(), "token")
    } else {
        "not run".to_string()
    };

    let ir_hint = if report.shown.ir {
        ""
    } else {
        "Press IR to build the intermediate representation."
    };

    let object_hint = if report.shown.object {
        ""
    } else {
        "Press OBJECT CODE to see the DATA and CODE bytes."
    };

    let values = [
        ("VERSION", escape(VERSION)),
        ("EXAMPLES", example_links()),
        ("PANELS", escape(&report.shown.panels_field())),
        ("ANALYSIS", escape(report.shown.analysis_field())),
        ("SOURCE", escape(&report.source)),
        ("SOURCE_STATS", escape(&source_stats(&report.source))),
        ("TOKENS", escape(&tokens)),
        ("TOKENS_META", escape(&tokens_meta)),
        (
            "TOKENS_BUTTON_CLASS",
            button_class(report.shown.tokens).to_string(),
        ),
        (
            "TOKENS_BUTTON_PRESSED",
            pressed(report.shown.tokens).to_string(),
        ),
        (
            "PARSER_BUTTON_CLASS",
            analysis_button_class(report.shown.analysis == Some(Phase::Parser)).to_string(),
        ),
        (
            "PARSER_BUTTON_PRESSED",
            pressed(report.shown.analysis == Some(Phase::Parser)).to_string(),
        ),
        (
            "SEMANTIC_BUTTON_CLASS",
            analysis_button_class(report.shown.analysis == Some(Phase::Semantic)).to_string(),
        ),
        (
            "SEMANTIC_BUTTON_PRESSED",
            pressed(report.shown.analysis == Some(Phase::Semantic)).to_string(),
        ),
        ("ANALYSIS_CLASS", analysis_class.to_string()),
        ("ANALYSIS_TEXT", escape(&analysis_text)),
        ("ANALYSIS_BADGE_CLASS", badge_class.to_string()),
        ("ANALYSIS_BADGE", badge_text.to_string()),
        ("IR_BUTTON_CLASS", button_class(report.shown.ir).to_string()),
        ("IR_BUTTON_PRESSED", pressed(report.shown.ir).to_string()),
        ("IR_HINT", ir_hint.to_string()),
        ("IR_ROWS", ir_rows(report.ir.as_ref())),
        (
            "OBJECT_BUTTON_CLASS",
            button_class(report.shown.object).to_string(),
        ),
        (
            "OBJECT_BUTTON_PRESSED",
            pressed(report.shown.object).to_string(),
        ),
        ("OBJECT_HINT", object_hint.to_string()),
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

fn button_class(shown: bool) -> &'static str {
    if shown {
        "main-button is-active"
    } else {
        "main-button"
    }
}

fn analysis_button_class(shown: bool) -> &'static str {
    if shown {
        "analysis-button is-active"
    } else {
        "analysis-button"
    }
}

fn pressed(shown: bool) -> &'static str {
    if shown { "true" } else { "false" }
}

/// The header links are built from the same list the server uses to load the
/// program, so a new example only has to be added in one place.
fn example_links() -> String {
    let mut links = String::new();

    for example in EXAMPLES {
        links.push_str(&format!(
            "<a class=\"example\" href=\"/?example={}\">{}</a>",
            escape(example.slug),
            escape(example.title)
        ));
    }

    links
}

fn source_stats(source: &str) -> String {
    let lines = if source.is_empty() {
        0
    } else {
        source.lines().count()
    };

    format!("{} · {}", count(lines, "line"), count(source.len(), "byte"))
}

fn count(number: usize, noun: &str) -> String {
    if number == 1 {
        format!("1 {noun}")
    } else {
        format!("{number} {noun}s")
    }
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

    #[test]
    fn examples_are_loaded_by_slug() {
        assert_eq!(example("default"), Some(DEFAULT_SOURCE));
        assert!(example("loop").expect("loop").contains("while"));
        assert!(
            example("type-error")
                .expect("type error")
                .contains("int a = true;")
        );
        assert_eq!(example("missing"), None);
    }

    #[test]
    fn the_stats_say_line_or_lines() {
        assert_eq!(source_stats(""), "0 lines · 0 bytes");
        assert_eq!(source_stats("a"), "1 line · 1 byte");
        assert_eq!(source_stats("a\nb"), "2 lines · 3 bytes");
    }

    #[test]
    fn run_all_opens_every_panel() {
        let mut shown = Shown::default();

        shown.apply("all");

        assert!(shown.tokens);
        assert!(shown.ir);
        assert!(shown.object);
        assert_eq!(shown.analysis, Some(Phase::Semantic));
        assert_eq!(shown.panels_field(), "tokens,ir,object");
        assert_eq!(shown.analysis_field(), "semantic");
    }

    #[test]
    fn the_open_panel_is_marked_in_the_page() {
        let mut report = Report::new("int a = 1;");
        report.shown.tokens = true;

        let page = render(&report);

        assert!(page.contains("main-button is-active"));
        assert!(page.contains("aria-pressed=\"true\""));
        assert!(page.contains("badge badge-idle"));
    }
}
