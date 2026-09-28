//! Foods and where they come from.

/// Where a food came from. See `CONTEXT.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoodSource {
    Usda,
    Cnf,
    OpenFoodFacts,
    Custom,
    Recipe,
    Import,
}

impl FoodSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Usda => "usda",
            Self::Cnf => "cnf",
            Self::OpenFoodFacts => "off",
            Self::Custom => "custom",
            Self::Recipe => "recipe",
            Self::Import => "import",
        }
    }
}
