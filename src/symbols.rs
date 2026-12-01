/// The semantic analyzer's variable table.
///
/// A Vec of pairs keeps declaration order, which matters twice: the DATA panel
/// and the IR list variables in the order they were written, and the
/// differential test reads the final values in that same order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SymbolTable {
    entries: Vec<(String, String)>,
}

impl SymbolTable {
    pub fn new() -> Self {
        SymbolTable::default()
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, data_type)| data_type.as_str())
    }

    pub fn contains(&self, name: &str) -> bool {
        self.entries.iter().any(|(key, _)| key == name)
    }

    /// Insert or replace. The semantic analyzer never replaces: a redeclaration
    /// is an error and returns before this call.
    pub fn insert(&mut self, name: String, data_type: String) {
        if let Some(entry) = self.entries.iter_mut().find(|(key, _)| *key == name) {
            entry.1 = data_type;
        } else {
            self.entries.push((name, data_type));
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries
            .iter()
            .map(|(name, data_type)| (name.as_str(), data_type.as_str()))
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

impl From<Vec<(String, String)>> for SymbolTable {
    fn from(entries: Vec<(String, String)>) -> Self {
        SymbolTable { entries }
    }
}
