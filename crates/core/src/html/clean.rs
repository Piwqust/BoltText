//! HTML that goes into somebody else's page or letter. The tags in a text may dress it up there, but nothing may run: the
//! text may come from a stranger, and whoever copies it does not read the tags.

use html5ever::{
    ParseOpts, QualName, local_name, namespace_url, ns, parse_fragment, serialize, serialize::SerializeOpts,
    tendril::TendrilSink as _,
};
use markup5ever_rcdom::{Handle, NodeData, RcDom, SerializableHandle};

use super::{escape, is_script};

/// Whether there may be a tag in it that sends the browser elsewhere or turns all addresses of the page around.
pub fn leads_away(html: &str) -> bool {
    let html = html.to_ascii_lowercase();
    html.contains("<meta") || html.contains("<base")
}

/// The same without tags that speak for the whole page, and without scripts and what brings some along. `guarded`: it goes
/// into a page of ours, which lets no script run by itself; there these may stay.
pub fn clean(html: &str, guarded: bool) -> String {
    let inside = QualName::new(None, ns!(html), local_name!("body"));
    let page = parse_fragment(RcDom::default(), ParseOpts::default(), inside, Vec::new()).one(html);
    let mut rest = vec![page.document.clone()];
    while let Some(node) = rest.pop() {
        node.children.borrow_mut().retain(|child| is_harmless(child, guarded));
        rest.extend(node.children.borrow().iter().cloned());
    }
    // The tree begins with an `<html>` nobody has written.
    let Some(root) = page.document.children.borrow().first().cloned() else { return String::new() };
    let mut out = Vec::new();
    let written = serialize(&mut out, &SerializableHandle::from(root), SerializeOpts::default());
    match String::from_utf8(out) {
        Ok(out) if written.is_ok() => out,
        _ => {
            let mut out = String::new();
            escape(html, &mut out);
            out
        }
    }
}

/// Whether a tag may stay; it loses the attributes that could run.
fn is_harmless(node: &Handle, guarded: bool) -> bool {
    let NodeData::Element { name, attrs, .. } = &node.data else { return true };
    let tag = &*name.local;
    // What is in the last two is read by some browsers only, and not by us.
    if matches!(tag, "base" | "meta" | "noscript" | "template") {
        return false;
    }
    if guarded {
        return true;
    }
    if matches!(tag, "script" | "object" | "embed" | "applet" | "link" | "animate" | "set") {
        return false;
    }
    let shown = matches!(tag, "img" | "image" | "source" | "video" | "audio");
    attrs.borrow_mut().retain(|attribute| {
        let key = attribute.name.local.to_ascii_lowercase();
        let leads = matches!(&*key, "href" | "src" | "action" | "formaction" | "data" | "background");
        !key.starts_with("on") && *key != *"srcdoc" && !(leads && !shown && is_script(&attribute.value))
    });
    true
}
