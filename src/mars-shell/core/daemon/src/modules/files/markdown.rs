use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, html};

pub(super) fn as_html(markdown: &str) -> String {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let shown = Parser::new_ext(markdown, options).filter(|event| {
        !matches!(
            event,
            Event::Html(_)
                | Event::InlineHtml(_)
                | Event::Start(Tag::Image { .. })
                | Event::End(TagEnd::Image)
        )
    });
    let mut page = String::with_capacity(markdown.len() * 3 / 2);
    html::push_html(&mut page, shown);
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_show_as_their_words_and_are_never_fetched() {
        let page = as_html(
            "[![build](https://ci/b.svg)](https://ci) ![logo][l]\n\n[l]: https://x/l.png\n",
        );
        assert_eq!(page, "<p><a href=\"https://ci\">build</a> logo</p>\n");
    }

    #[test]
    fn raw_html_is_left_out() {
        let page = as_html(
            "<p align=\"center\"><img src=\"https://x/b.svg\"></p>\n\nPress <kbd>Ctrl</kbd>.\n",
        );
        assert_eq!(page, "<p>Press Ctrl.</p>\n");
    }

    #[test]
    fn code_shows_html_as_text() {
        let page = as_html("```html\n<img src=\"x.png\">\n```\n");
        assert_eq!(
            page,
            "<pre><code class=\"language-html\">&lt;img src=\"x.png\"&gt;\n</code></pre>\n"
        );
    }
}
