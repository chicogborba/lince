use gpui::*;
use std::collections::HashMap;

use crate::themes::catppuccin_macchiato::*;

/// A single parsed HTML node (simplified)
#[derive(Clone, Debug)]
enum HtmlNode {
    Text(String),
    Element {
        tag: String,
        attrs: HashMap<String, String>,
        children: Vec<HtmlNode>,
    },
}

/// Represents data that can be injected into an HTML template from Rust
#[derive(Clone, Debug, Default)]
pub struct TemplateData {
    pub variables: HashMap<String, String>,
}

impl TemplateData {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.variables.insert(key.into(), value.into());
    }
}

/// A widget that renders HTML templates with data from Rust.
/// Each instance loads an HTML template string, substitutes `{{variable}}`
/// placeholders with real data, then parses and renders as native GPUI elements.
pub struct HtmlWidget {
    /// The raw HTML template string (with {{placeholders}})
    template: String,
    /// The name/title shown in the header
    pub name: String,
    /// Data injected from Rust
    data: TemplateData,
    /// Rendered width
    width: f32,
    /// Rendered height
    height: f32,
}

impl HtmlWidget {
    pub fn new(name: String, template: String, data: TemplateData, width: f32, height: f32) -> Self {
        Self {
            template,
            name,
            data,
            width,
            height,
        }
    }

    /// Update the data and re-render
    pub fn set_data(&mut self, data: TemplateData, cx: &mut Context<Self>) {
        self.data = data;
        cx.notify();
    }

    /// Update a single variable
    pub fn set_variable(&mut self, key: impl Into<String>, value: impl Into<String>, cx: &mut Context<Self>) {
        self.data.set(key, value);
        cx.notify();
    }

    /// Update the template HTML
    pub fn set_template(&mut self, template: String, cx: &mut Context<Self>) {
        self.template = template;
        cx.notify();
    }

    pub fn set_size(&mut self, width: f32, height: f32, cx: &mut Context<Self>) {
        self.width = width;
        self.height = height;
        cx.notify();
    }

    /// Substitute {{placeholders}} in template with data values
    fn render_template(&self) -> String {
        let mut result = self.template.clone();
        for (key, value) in &self.data.variables {
            let placeholder = format!("{{{{{}}}}}", key);
            result = result.replace(&placeholder, value);
        }
        // Remove any remaining unresolved placeholders
        let re_start = "{{";
        let re_end = "}}";
        loop {
            if let Some(start) = result.find(re_start) {
                if let Some(end) = result[start..].find(re_end) {
                    result.replace_range(start..start + end + 2, "");
                } else {
                    break;
                }
            } else {
                break;
            }
        }
        result
    }

    /// Minimal HTML parser - turns HTML string into HtmlNode tree
    fn parse_html(input: &str) -> Vec<HtmlNode> {
        let mut nodes = Vec::new();
        let mut remaining = input.trim();

        while !remaining.is_empty() {
            if remaining.starts_with('<') {
                // Check for closing tag - stop
                if remaining.starts_with("</") {
                    break;
                }

                // Parse opening tag
                if let Some(tag_end) = remaining.find('>') {
                    let tag_content = &remaining[1..tag_end];
                    let is_self_closing = tag_content.ends_with('/');
                    let tag_content = tag_content.trim_end_matches('/').trim();

                    let mut parts = tag_content.split_whitespace();
                    let tag_name = parts.next().unwrap_or("div").to_lowercase();

                    // Parse attributes
                    let mut attrs = HashMap::new();
                    let attr_str = tag_content
                        .strip_prefix(&tag_name)
                        .unwrap_or("")
                        .trim();
                    Self::parse_attributes(attr_str, &mut attrs);

                    if is_self_closing
                        || matches!(tag_name.as_str(), "br" | "hr" | "img" | "input" | "meta" | "link")
                    {
                        nodes.push(HtmlNode::Element {
                            tag: tag_name,
                            attrs,
                            children: vec![],
                        });
                        remaining = &remaining[tag_end + 1..];
                    } else {
                        // Parse children until closing tag
                        let after_open = &remaining[tag_end + 1..];
                        let children = Self::parse_html(after_open);

                        // Find and skip closing tag
                        let close_tag = format!("</{}>", tag_name);
                        if let Some(close_pos) = remaining.find(&close_tag) {
                            remaining = &remaining[close_pos + close_tag.len()..];
                        } else {
                            remaining = "";
                        }

                        nodes.push(HtmlNode::Element {
                            tag: tag_name,
                            attrs,
                            children,
                        });
                    }
                } else {
                    // Malformed tag, treat as text
                    nodes.push(HtmlNode::Text(remaining.to_string()));
                    break;
                }
            } else {
                // Text content
                let text_end = remaining.find('<').unwrap_or(remaining.len());
                let text = remaining[..text_end].trim();
                if !text.is_empty() {
                    nodes.push(HtmlNode::Text(text.to_string()));
                }
                remaining = &remaining[text_end..];
            }

            remaining = remaining.trim_start();
        }

        nodes
    }

    /// Parse HTML attributes from a string like: class="foo" style="color: red"
    fn parse_attributes(input: &str, attrs: &mut HashMap<String, String>) {
        let mut s = input.trim();
        while !s.is_empty() {
            // Find attr name
            let eq_pos = match s.find('=') {
                Some(p) => p,
                None => break,
            };
            let attr_name = s[..eq_pos].trim().to_lowercase();
            s = s[eq_pos + 1..].trim();

            // Find attr value (quoted)
            let (value, rest) = if s.starts_with('"') {
                let end = s[1..].find('"').map(|p| p + 1).unwrap_or(s.len());
                (&s[1..end], &s[end + 1..])
            } else if s.starts_with('\'') {
                let end = s[1..].find('\'').map(|p| p + 1).unwrap_or(s.len());
                (&s[1..end], &s[end + 1..])
            } else {
                let end = s.find(char::is_whitespace).unwrap_or(s.len());
                (&s[..end], &s[end..])
            };

            attrs.insert(attr_name, value.to_string());
            s = rest.trim();
        }
    }

    /// Convert parsed HTML nodes into GPUI elements
    fn render_nodes(nodes: &[HtmlNode]) -> Vec<AnyElement> {
        nodes.iter().filter_map(|node| Self::render_node(node)).collect()
    }

    fn render_node(node: &HtmlNode) -> Option<AnyElement> {
        match node {
            HtmlNode::Text(text) => {
                if text.trim().is_empty() {
                    None
                } else {
                    Some(div().child(text.clone()).into_any_element())
                }
            }
            HtmlNode::Element { tag, attrs, children } => {
                let child_elements = Self::render_nodes(children);
                let class = attrs.get("class").cloned().unwrap_or_default();

                Some(match tag.as_str() {
                    "h1" => div()
                        .text_size(px(24.0))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_color(rgb(TEXT))
                        .pb_2()
                        .children(child_elements)
                        .into_any_element(),

                    "h2" => div()
                        .text_size(px(18.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(TEXT))
                        .pb_2()
                        .children(child_elements)
                        .into_any_element(),

                    "h3" => div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(SUBTEXT1))
                        .pb_1()
                        .children(child_elements)
                        .into_any_element(),

                    "p" => div()
                        .text_sm()
                        .text_color(rgb(TEXT))
                        .pb_1()
                        .line_height(relative(1.5))
                        .children(child_elements)
                        .into_any_element(),

                    "strong" | "b" => div()
                        .font_weight(FontWeight::BOLD)
                        .children(child_elements)
                        .into_any_element(),

                    "em" | "i" => div()
                        .text_color(rgb(SUBTEXT1))
                        .children(child_elements)
                        .into_any_element(),

                    "code" => div()
                        .font_family("monospace")
                        .text_xs()
                        .bg(rgb(SURFACE0))
                        .rounded_sm()
                        .px_1()
                        .py_0p5()
                        .text_color(rgb(GREEN))
                        .children(child_elements)
                        .into_any_element(),

                    "pre" => div()
                        .font_family("monospace")
                        .text_xs()
                        .bg(rgb(SURFACE0))
                        .rounded_md()
                        .p_2()
                        .mb_2()
                        .text_color(rgb(TEXT))
                        .overflow_hidden()
                        .children(child_elements)
                        .into_any_element(),

                    "ul" => div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .pl_3()
                        .pb_1()
                        .children(child_elements)
                        .into_any_element(),

                    "ol" => div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .pl_3()
                        .pb_1()
                        .children(child_elements)
                        .into_any_element(),

                    "li" => div()
                        .flex()
                        .flex_row()
                        .gap_1()
                        .text_sm()
                        .text_color(rgb(TEXT))
                        .child(
                            div()
                                .text_color(rgb(OVERLAY1))
                                .child("•"),
                        )
                        .child(
                            div().flex().flex_row().children(child_elements),
                        )
                        .into_any_element(),

                    "table" => div()
                        .flex()
                        .flex_col()
                        .w_full()
                        .border_1()
                        .border_color(rgb(SURFACE1))
                        .rounded_md()
                        .overflow_hidden()
                        .mb_2()
                        .children(child_elements)
                        .into_any_element(),

                    "thead" => div()
                        .bg(rgb(SURFACE0))
                        .font_weight(FontWeight::BOLD)
                        .text_xs()
                        .text_color(rgb(BLUE))
                        .children(child_elements)
                        .into_any_element(),

                    "tbody" => div()
                        .flex()
                        .flex_col()
                        .children(child_elements)
                        .into_any_element(),

                    "tr" => div()
                        .flex()
                        .flex_row()
                        .border_b_1()
                        .border_color(rgb(SURFACE0))
                        .children(child_elements)
                        .into_any_element(),

                    "th" => div()
                        .flex_1()
                        .px_2()
                        .py_1()
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(BLUE))
                        .border_r_1()
                        .border_color(rgb(SURFACE1))
                        .children(child_elements)
                        .into_any_element(),

                    "td" => div()
                        .flex_1()
                        .px_2()
                        .py_1()
                        .text_xs()
                        .text_color(rgb(TEXT))
                        .border_r_1()
                        .border_color(rgb(SURFACE0))
                        .children(child_elements)
                        .into_any_element(),

                    "hr" => div()
                        .w_full()
                        .h(px(1.0))
                        .bg(rgb(SURFACE1))
                        .my_2()
                        .into_any_element(),

                    "br" => div()
                        .h(px(8.0))
                        .into_any_element(),

                    "span" => {
                        let el = div().flex().flex_row().children(child_elements);
                        if class.contains("badge") {
                            el.bg(rgb(SURFACE0))
                                .rounded_sm()
                                .px_1()
                                .py_0p5()
                                .text_xs()
                                .text_color(rgb(BLUE))
                                .into_any_element()
                        } else {
                            el.into_any_element()
                        }
                    }

                    // Default: div-like container
                    _ => {
                        let el = div()
                            .flex()
                            .flex_col()
                            .children(child_elements);

                        // Apply class-based styling
                        if class.contains("widget") {
                            el.p_1().into_any_element()
                        } else if class.contains("list") {
                            el.gap_1().into_any_element()
                        } else if class.contains("row") {
                            el.flex_row()
                                .gap_2()
                                .items_center()
                                .into_any_element()
                        } else if class.contains("card") {
                            el.bg(rgb(SURFACE0))
                                .rounded_md()
                                .p_2()
                                .mb_1()
                                .into_any_element()
                        } else if class.contains("highlight") {
                            el.bg(rgb(SURFACE0))
                                .rounded_sm()
                                .p_1()
                                .into_any_element()
                        } else {
                            el.into_any_element()
                        }
                    }
                })
            }
        }
    }
}

impl Render for HtmlWidget {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        // Substitute data into template
        let rendered_html = self.render_template();
        // Parse HTML into node tree
        let nodes = Self::parse_html(&rendered_html);
        // Convert to GPUI elements
        let elements = Self::render_nodes(&nodes);

        div()
            .w(px(self.width))
            .h(px(self.height))
            .bg(rgb(BASE))
            .border_1()
            .border_color(rgb(SURFACE1))
            .rounded_lg()
            .overflow_hidden()
            .flex()
            .flex_col()
            // Title bar
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .bg(rgb(SURFACE0))
                    .border_b_1()
                    .border_color(rgb(SURFACE1))
                    .px_3()
                    .py_1()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(BLUE))
                            .child(self.name.clone()),
                    ),
            )
            // Content area
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .p_2()
                    .flex()
                    .flex_col()
                    .children(elements),
            )
    }
}

// ── Helper functions to build TemplateData from Rust domain types ──

/// Build the HTML for a list of collections
pub fn collections_to_html(collections: &[(domain::clean::collection::Collection, Vec<domain::dirty::view::QueriedView>)]) -> String {
    let mut html = String::new();
    for (collection, views) in collections {
        html.push_str(&format!(
            r#"<div class="card"><div class="row"><span class="badge">{}</span><strong>{}</strong></div>"#,
            collection.id, collection.name
        ));
        if !views.is_empty() {
            html.push_str("<ul>");
            for view in views {
                html.push_str(&format!(
                    "<li><span class=\"badge\">{}</span> {}</li>",
                    view.quantity, view.name
                ));
            }
            html.push_str("</ul>");
        }
        html.push_str("</div>");
    }
    html
}

/// Build the HTML for table headers
pub fn table_headers_to_html(headers: &[String]) -> String {
    headers
        .iter()
        .map(|h| format!("<th>{}</th>", h))
        .collect::<String>()
}

/// Build the HTML for table rows
pub fn table_rows_to_html(data: &[std::collections::HashMap<String, String>], headers: &[String]) -> String {
    let mut html = String::new();
    for row in data {
        html.push_str("<tr>");
        for header in headers {
            let value = row.get(header).map(|s| s.as_str()).unwrap_or("");
            html.push_str(&format!("<td>{}</td>", value));
        }
        html.push_str("</tr>");
    }
    html
}

/// Load an HTML template from the templates directory
pub fn load_template(template_name: &str) -> String {
    let template_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/templates/");
    let path = format!("{}{}", template_dir, template_name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| {
        format!("<p>Error loading template '{}': {}</p>", template_name, e)
    })
}

/// List all .html template files available
pub fn list_templates() -> Vec<String> {
    let template_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/templates/");
    match std::fs::read_dir(template_dir) {
        Ok(entries) => entries
            .filter_map(|entry| {
                let entry = entry.ok()?;
                let name = entry.file_name().to_string_lossy().to_string();
                if name.ends_with(".html") {
                    Some(name)
                } else {
                    None
                }
            })
            .collect(),
        Err(_) => vec![],
    }
}
