//! 思源更新片段的块级形状。
use crate::md;
use serde_json::Value;

#[derive(Debug, PartialEq, Eq)]
pub struct BlockFragmentShape {
    pub root_blocks: u32,
    pub wrapped_blocks: u32,
    pub outer_type: Option<String>,
}

pub fn inspect_block_fragment(data: &str, is_dom: bool) -> BlockFragmentShape {
    let mut options = md::Options::siyuan();
    let tree = if is_dom {
        super::block_dom::block_dom_to_tree(data, &options)
    } else {
        // 与内核 DataBlockDOM 一样识别思源的行内 HTML 标记。
        options.html_tag2_text_mark = true;
        md::parse_with(data, &options)
    };
    let mut blocks = fragment_children(&tree);
    let first = blocks.next();
    let root_blocks = u32::from(first.is_some()) + blocks.count() as u32;
    let mut shape = BlockFragmentShape {
        root_blocks,
        wrapped_blocks: 0,
        outer_type: None,
    };
    if let Some(block) = first.filter(|_| root_blocks == 1) {
        let outer = block["Type"].as_str().unwrap_or_default();
        shape.outer_type = Some(outer.to_owned());
        if matches!(outer, "NodeList" | "NodeMindmap") {
            shape.wrapped_blocks = fragment_children(block).count() as u32;
        }
    }
    shape
}

fn fragment_children(node: &Value) -> impl Iterator<Item = &Value> {
    node["Children"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|child| {
            child["Type"]
                .as_str()
                .is_some_and(|ty| ty != "NodeKramdownBlockIAL" && super::format::is_block_type(ty))
        })
}
