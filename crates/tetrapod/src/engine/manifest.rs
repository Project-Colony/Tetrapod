//! Listing what leaves, each time it does: a parcel can have waited for days,
//! or have been cut in the middle.

use super::failure::Failure;
use super::names;
use super::parcel::{self, Chosen, Listed};
use super::shelf::Settled;
use super::stop::Stop;
use std::collections::{HashMap, HashSet};

/// A parcel as it is now.
#[derive(Debug, Default, PartialEq)]
pub struct Manifest {
    /// Those that were listed before keep their place.
    pub files: Vec<Listed>,
    /// Those of `files` that cannot leave, and why.
    pub missing: HashMap<usize, Failure>,
    /// What was chosen and could not be listed at all.
    pub unread: Vec<(String, Failure)>,
    /// The names of those that changed since the last list.
    pub renewed: Vec<String>,
    /// The names of the keys and passwords among those that still have to leave.
    pub secrets: Vec<String>,
}

impl Manifest {
    /// Those that still have to leave.
    pub fn to_send<'a>(
        &'a self,
        settled: &'a Settled,
    ) -> impl Iterator<Item = (usize, &'a Listed)> {
        let files = self.files.iter().enumerate();
        files.filter(|(place, _)| !settled.has(*place) && !self.missing.contains_key(place))
    }
}

/// Lists everything that was `chosen`, after what was listed `before`. Two that
/// would have the same name over there get a number. The rest of a file that
/// changed is what counts, but one that has arrived stays as it was.
pub fn list(chosen: &[Chosen], before: Vec<Listed>, settled: &Settled, stop: &Stop) -> Manifest {
    let known: HashMap<_, _> = before
        .iter()
        .enumerate()
        .map(|(place, file)| (file.path.clone(), place))
        .collect();
    let mut manifest = Manifest {
        files: before,
        ..Manifest::default()
    };
    let mut seen = vec![false; manifest.files.len()];
    let mut taken = HashSet::new();
    for Chosen { path, without, .. } in chosen {
        let own = parcel::name_of(path);
        let name = (0..)
            .map(|number| names::numbered(&own, number))
            .find(|name| !taken.contains(name))
            .expect("the numbers do not run out");
        taken.insert(name.clone());
        let listed = parcel::list(path, without, |mut now, bulk| {
            let place = known.get(&now.path).copied();
            let has_left = place.is_some_and(|place| settled.has(place));
            let is_secret = !has_left && parcel::keeps_secret(&now, bulk);
            let sent_as = if let Some(place) = place {
                seen[place] = true;
                let file = &mut manifest.files[place];
                if !settled.has(place) && (file.bytes, file.modified) != (now.bytes, now.modified) {
                    manifest.renewed.push(file.sent_as.clone());
                    (file.bytes, file.modified) = (now.bytes, now.modified);
                }
                &file.sent_as
            } else {
                now.sent_as.replace_range(..own.len(), &name);
                &manifest.files.push_mut(now).sent_as
            };
            if is_secret {
                manifest.secrets.push(sent_as.clone());
            }
            stop.why().is_none()
        });
        // Its files, when they are known, are told one by one.
        if let Err(why) = listed
            && !known.keys().any(|file| file.starts_with(path))
        {
            manifest.unread.push((own, why));
        }
    }
    if stop.why().is_some() {
        return manifest;
    }
    for place in (0..seen.len()).filter(|place| !seen[*place] && !settled.has(*place)) {
        let details = std::fs::symlink_metadata(&manifest.files[place].path);
        // One that is there and was not listed is no longer a file.
        let why = details.map_or_else(|error| parcel::why_not_read(&error), |_| Failure::Vanished);
        manifest.missing.insert(place, why);
    }
    manifest
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    fn chosen(paths: &[&Path]) -> Vec<Chosen> {
        let paths = paths.iter().map(|path| Chosen {
            item: None,
            path: path.to_path_buf(),
            without: Vec::new(),
        });
        paths.collect()
    }

    fn names(manifest: &Manifest) -> Vec<&str> {
        let files = manifest.files.iter();
        files.map(|file| file.sent_as.as_str()).collect()
    }

    #[test]
    fn what_changed_since_the_last_list_is_named() {
        let root = tempfile::tempdir().unwrap();
        let camera = root.path().join("Camera");
        fs::create_dir(&camera).unwrap();
        for name in ["1.jpg", "2.jpg", "3.jpg", "4.jpg"] {
            fs::write(camera.join(name), name).unwrap();
        }
        let chosen = chosen(&[&camera]);
        let first = list(&chosen, Vec::new(), &Settled::default(), &Stop::default());
        assert_eq!(names(&first)[..2], ["Camera/1.jpg", "Camera/2.jpg"]);
        assert!(first.missing.is_empty() && first.renewed.is_empty());

        fs::write(camera.join("0.jpg"), "new").unwrap();
        fs::remove_file(camera.join("1.jpg")).unwrap();
        fs::write(camera.join("2.jpg"), "arrived, then changed").unwrap();
        fs::remove_file(camera.join("3.jpg")).unwrap();
        fs::write(camera.join("4.jpg"), "changed").unwrap();
        let settled = Settled {
            done: [0, 1].into(),
            ..Settled::default()
        };
        let second = list(&chosen, first.files.clone(), &settled, &Stop::default());
        assert_eq!(names(&second)[..4], names(&first)[..], "same places");
        assert_eq!(names(&second)[4], "Camera/0.jpg");
        assert_eq!(second.missing, HashMap::from([(2, Failure::Vanished)]));
        assert_eq!(second.renewed, ["Camera/4.jpg"]);
        assert_eq!(second.files[1], first.files[1], "what arrived");
        let left: Vec<usize> = second.to_send(&settled).map(|(place, _)| place).collect();
        assert_eq!(left, [3, 4]);

        // The whole folder went away: its files are named, not the folder.
        fs::remove_dir_all(&camera).unwrap();
        let third = list(&chosen, second.files, &settled, &Stop::default());
        assert_eq!((third.missing.len(), third.unread.len()), (3, 0));
        let none = list(&chosen, Vec::new(), &settled, &Stop::default());
        assert_eq!(none.unread, [("Camera".to_string(), Failure::Vanished)]);
    }

    #[test]
    fn the_same_name_twice_keeps_its_number_the_next_time() {
        let root = tempfile::tempdir().unwrap();
        let paths = ["a/same.txt", "b/same.txt"].map(|name| root.path().join(name));
        for path in &paths {
            fs::create_dir(path.parent().unwrap()).unwrap();
            fs::write(path, "x").unwrap();
        }
        let chosen = chosen(&[&paths[0], &paths[1]]);
        let stop = Stop::default();
        let first = list(&chosen, Vec::new(), &Settled::default(), &stop);
        assert_eq!(names(&first), ["same.txt", "same (1).txt"]);
        fs::remove_file(&paths[0]).unwrap();
        let second = list(&chosen, first.files.clone(), &Settled::default(), &stop);
        assert_eq!(names(&second), names(&first));
        assert_eq!(second.missing.len(), 1);
    }
}
