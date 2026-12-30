// Copyright 2026 agwlvssainokuni
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! ビューアを中心に置いた HTML ページの組み立て。
//!
//! スタイルもスクリプトもデータもすべて埋め込むので、できあがった 1 つのファイルだけで動く。

use serde::Serialize;

const TEMPLATE: &str = include_str!("../assets/page.html");
const STYLE: &str = include_str!("../assets/viewer.css");
/// ビューアのスクリプト。それぞれが 1 つの名前を定義し、後のものが前のものを使う。
const SCRIPTS: [&str; 5] = [
    include_str!("../assets/dom.js"),
    include_str!("../assets/geometry.js"),
    include_str!("../assets/renderer.js"),
    include_str!("../assets/chart.js"),
    include_str!("../assets/viewer.js"),
];

/// ビューアに、ページごとの部品を加えたもの。
///
/// 部品はどれも HTML、CSS、JavaScript の断片で、そのまま差し込む。
#[derive(Debug, Clone, Copy, Default)]
pub struct Page<'a> {
    /// 表題の下の説明。
    pub intro: &'a str,
    /// 場面を選ぶ欄の名前。
    pub list: &'a str,
    /// ビューアの上に置く部品。
    pub above: &'a str,
    /// ビューアの横の列に加える部品。
    pub aside: &'a str,
    /// ビューアの下に置く部品。
    pub below: &'a str,
    pub style: &'a str,
    /// ビューアの後に実行するスクリプト。`Dom`, `Chart`, `Viewer` を使える。
    pub script: &'a str,
    /// スクリプトが読むデータ。`(要素の id, 内容)` の並び。
    pub data: &'a [(&'a str, &'a str)],
}

impl Page<'_> {
    /// HTML にする。
    ///
    /// # Panics
    ///
    /// データに `</script` が含まれるとき。JSON は [`json`] で作れば含まれない。
    pub fn render(&self) -> String {
        let mut data = String::new();
        for (id, content) in self.data {
            assert!(!content.contains("</script"), "{id} が途中で閉じてしまう");
            data += &format!("<script id=\"{id}\" type=\"text/plain\">{content}</script>\n");
        }
        fill(
            TEMPLATE,
            &[
                ("intro", self.intro),
                ("list", self.list),
                ("above", self.above),
                ("aside", self.aside),
                ("below", self.below),
                ("style", &[STYLE, self.style].concat()),
                ("script", &[&SCRIPTS.concat(), self.script].concat()),
                ("data", &data),
            ],
        )
    }
}

/// [`Page::data`] に埋め込める JSON。
pub fn json(value: &impl Serialize) -> String {
    let text = serde_json::to_string(value).expect("数と文字列だけなので必ず変換できる");
    // 文字列の中に "</script>" があっても、要素が途中で閉じないようにする。
    text.replace('<', "\\u003c")
}

/// ひな型の `{{名前}}` を置き換える。差し込んだ内容の中は調べない。
fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut filled = String::new();
    let mut rest = template;
    while let Some((before, after)) = rest.split_once("{{") {
        let (name, after) = after.split_once("}}").expect("印は }} で閉じる");
        let (_, value) = values
            .iter()
            .find(|(key, _)| *key == name)
            .unwrap_or_else(|| panic!("{name} に差し込む内容がない"));
        filled += before;
        filled += value;
        rest = after;
    }
    filled + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_every_part_once() {
        let html = Page {
            intro: "[intro]",
            list: "[list]",
            above: "[above]",
            aside: "[aside]",
            below: "[below]",
            style: "[style]",
            script: "[script]",
            data: &[("numbers", "[data]")],
        }
        .render();
        for part in [
            "[intro]", "[list]", "[above]", "[aside]", "[below]", "[style]", "[script]", "[data]",
        ] {
            assert_eq!(html.matches(part).count(), 1, "{part}");
        }
        assert!(!html.contains("{{"));
    }

    #[test]
    fn inserted_text_is_not_filled_again() {
        assert_eq!(
            fill("<{{a}}|{{b}}>", &[("a", "{{b}}"), ("b", "2")]),
            "<{{b}}|2>"
        );
    }

    #[test]
    #[should_panic(expected = "途中で閉じてしまう")]
    fn refuses_data_that_would_close_the_element() {
        let page = Page {
            data: &[("bad", "</script>")],
            ..Page::default()
        };
        page.render();
    }
}
