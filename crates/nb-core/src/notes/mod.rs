pub mod frontmatter;
pub mod links;
pub mod rename;
pub mod resolver;

pub use frontmatter::{split as split_front_matter, FrontMatter};
pub use links::{
    extract_tags, extract_wikilinks, is_dangerous_scheme, is_external, join_relative, LinkKind,
    LinkResolver, RawLink, Resolution,
};
pub use resolver::{LinkMap, VaultLinkResolver};
