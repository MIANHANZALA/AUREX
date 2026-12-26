#[derive(Debug, Clone)]
pub struct CategoryItem {
    pub name: String,
    pub extensions: String,
    pub item_count: u32,
    pub directory: String,
    #[allow(dead_code)]
    pub storage_share: f32,
}
