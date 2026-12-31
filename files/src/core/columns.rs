use super::order::By;
use niri_shell_tongue::word;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Size,
    Kind,
    Owner,
    Group,
    Mode,
    Accessed,
    Created,
    Modified,
    Star,
}

pub const ALL: [(Column, &str, &str, Option<By>); 9] = [
    (Column::Size, "size", word!("Size"), Some(By::Size)),
    (Column::Kind, "type", word!("Type"), Some(By::Kind)),
    (Column::Owner, "owner", word!("Owner"), Some(By::Owner)),
    (Column::Group, "group", word!("Group"), Some(By::Group)),
    (Column::Mode, "permissions", word!("Permissions"), Some(By::Mode)),
    (Column::Accessed, "accessed", word!("Accessed"), Some(By::Accessed)),
    (Column::Created, "created", word!("Created"), Some(By::Created)),
    (Column::Modified, "modified", word!("Modified"), Some(By::Modified)),
    (Column::Star, "star", word!("Starred"), None),
];

pub const USUAL: [Column; 3] = [Column::Size, Column::Modified, Column::Star];

pub fn read(text: &str) -> Vec<Column> {
    let known = ALL.iter().filter(|(_, word, ..)| text.split(';').any(|part| part == *word));
    known.map(|(column, ..)| *column).collect()
}

pub fn write(columns: &[Column]) -> String {
    let words: Vec<&str> = columns.iter().map(|column| ALL[*column as usize].1).collect();
    words.join(";")
}

pub fn fitting(chosen: &[Column], narrow: bool, trash: bool) -> Vec<Column> {
    let told = |column: &&Column| **column != Column::Star;
    if narrow {
        let best = chosen.iter().find(|column| **column == Column::Modified).or(chosen.iter().find(told));
        return best.into_iter().copied().collect();
    }
    chosen.iter().filter(|column| !trash || told(column)).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use Column::*;

    #[test]
    fn a_choice_is_written_and_read_back() {
        assert_eq!(write(&[Kind, Modified]), "type;modified");
        assert_eq!(read("modified;lung-tung;type"), [Kind, Modified]);
        assert_eq!(read(""), []);
        assert_eq!(read(&write(&USUAL)), USUAL);
    }

    #[test]
    fn a_narrow_window_keeps_one_column() {
        assert_eq!(fitting(&[Size, Kind, Modified, Star], true, false), [Modified]);
        assert_eq!(fitting(&[Kind, Owner, Star], true, false), [Kind]);
        assert_eq!(fitting(&[Star], true, false), []);
    }

    #[test]
    fn nothing_in_the_trash_has_a_star() {
        assert_eq!(fitting(&USUAL, false, true), [Size, Modified]);
        assert_eq!(fitting(&USUAL, false, false), USUAL);
    }
}
