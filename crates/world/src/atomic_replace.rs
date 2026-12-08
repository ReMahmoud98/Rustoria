//! Provider-independent state machine for safe replacement of one world document.
//!
//! Android implements only the primitive SAF operations. Ordering, validation,
//! recovery, rollback, and error policy remain authoritative in Rust.

/// Primitive document operations supplied by a platform storage adapter.
pub trait AtomicReplaceOperations {
    type Document: Clone;

    fn find(&mut self, name: &str) -> Result<Option<Self::Document>, String>;
    fn validate(&mut self, document: &Self::Document, logical_name: &str)
        -> Result<(), String>;
    fn create_and_write(
        &mut self,
        name: &str,
        bytes: &[u8],
    ) -> Result<Option<Self::Document>, String>;
    fn rename(
        &mut self,
        document: &Self::Document,
        new_name: &str,
    ) -> Result<Option<Self::Document>, String>;
    fn delete(&mut self, document: &Self::Document) -> Result<(), String>;
    fn delete_quietly(&mut self, document: &Self::Document);
}

/// Restores a lone validated backup and refuses ambiguous provider copy states.
pub fn recover<O: AtomicReplaceOperations>(
    operations: &mut O,
    name: &str,
) -> Result<(), String> {
    let current = operations.find(name)?;
    let backup_name = format!("{name}.bak");
    let backup = operations.find(&backup_name)?;

    if current.is_some() && backup.is_some() {
        return Err(ambiguous_recovery_pair());
    }
    if current.is_some() || backup.is_none() {
        return Ok(());
    }

    let backup = backup.expect("backup presence was checked");
    operations.validate(&backup, name)?;
    if operations.rename(&backup, name)?.is_none() {
        return Err(format!(
            "The previous save is recoverable as {backup_name}, but the provider could not restore it."
        ));
    }

    let restored = operations.find(name)?;
    let remaining_backup = operations.find(&backup_name)?;
    if restored.is_some() && remaining_backup.is_some() {
        return Err(ambiguous_recovery_pair());
    }
    if restored.is_none() {
        return Err(format!(
            "The previous save remains recoverable as {backup_name}, but the provider did not publish the restored file."
        ));
    }
    Ok(())
}

/// Replaces a document using durable staging, backup, install, and rollback.
pub fn replace<O: AtomicReplaceOperations>(
    operations: &mut O,
    name: &str,
    bytes: &[u8],
) -> Result<(), String> {
    recover(operations, name)?;

    let temporary_name = format!("{name}.tmp");
    let backup_name = format!("{name}.bak");
    let mut current = operations.find(name)?;
    let mut backup = operations.find(&backup_name)?;

    if current.is_some() && backup.is_some() {
        return Err(ambiguous_recovery_pair());
    }
    if let Some(document) = current.as_ref() {
        operations.validate(document, name)?;
    }

    if let Some(temporary) = operations.find(&temporary_name)? {
        operations.delete(&temporary)?;
    }

    let temporary = operations
        .create_and_write(&temporary_name, bytes)?
        .ok_or_else(|| "Could not create temporary save file.".to_owned())?;

    let recheck = (|| {
        current = operations.find(name)?;
        backup = operations.find(&backup_name)?;
        if current.is_some() && backup.is_some() {
            return Err(ambiguous_recovery_pair());
        }
        if backup.is_some() {
            return Err(
                "A recovery backup appeared while staging; refusing to overwrite it.".to_owned(),
            );
        }
        Ok(())
    })();
    if let Err(error) = recheck {
        operations.delete_quietly(&temporary);
        return Err(error);
    }

    let mut old_moved = false;
    if let Some(document) = current.as_ref() {
        let moved = match operations.rename(document, &backup_name) {
            Ok(Some(moved)) => moved,
            Ok(None) => {
                operations.delete_quietly(&temporary);
                return Err(
                    "Storage provider cannot safely stage the previous save.".to_owned(),
                );
            }
            Err(error) => {
                operations.delete_quietly(&temporary);
                return Err(error);
            }
        };
        backup = Some(moved);
        old_moved = true;
    }

    let installed = match operations.rename(&temporary, name) {
        Ok(Some(installed)) => installed,
        Ok(None) => {
            let error = "Storage provider could not finalize the new save.".to_owned();
            rollback(
                operations,
                name,
                &backup_name,
                backup.as_ref(),
                old_moved,
                &error,
            )?;
            operations.delete_quietly(&temporary);
            return Err(error);
        }
        Err(error) => {
            rollback(
                operations,
                name,
                &backup_name,
                backup.as_ref(),
                old_moved,
                &error,
            )?;
            operations.delete_quietly(&temporary);
            return Err(error);
        }
    };
    let _ = installed;

    if old_moved {
        if let Some(backup) = backup.as_ref() {
            operations.delete(backup).map_err(|error| {
                format!(
                    "The new save was installed, but the provider could not confirm cleanup of the previous backup. Verify the storage folder before retrying. ({error})"
                )
            })?;
        }
    }
    Ok(())
}

fn rollback<O: AtomicReplaceOperations>(
    operations: &mut O,
    name: &str,
    backup_name: &str,
    backup: Option<&O::Document>,
    old_moved: bool,
    install_error: &str,
) -> Result<(), String> {
    if !old_moved {
        return Ok(());
    }
    let Some(backup) = backup else {
        return Err(format!(
            "Save replacement failed. The previous file remains at {backup_name} if the provider did not complete rollback. ({install_error})"
        ));
    };
    let rollback = match operations.rename(backup, name) {
        Ok(Some(_)) => Ok(()),
        Ok(None) => Err(format!("The previous save remains recoverable as {backup_name}.")),
        Err(error) => Err(error),
    };
    rollback.map_err(|error| {
        format!(
            "Save replacement failed. The previous file remains at {backup_name} if the provider did not complete rollback. ({install_error}; rollback: {error})"
        )
    })
}

fn ambiguous_recovery_pair() -> String {
    "Both the save file and its recovery backup exist; refusing to replace either until the pair can be verified safely."
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::{recover, replace, AtomicReplaceOperations};
    use std::collections::HashMap;

    const TARGET: &str = "world.rstw";
    const OLD: &[u8] = &[1, 2, 3];
    const NEW: &[u8] = &[4, 5, 6];

    #[derive(Clone, Debug)]
    struct Document {
        name: String,
        bytes: Vec<u8>,
    }

    #[derive(Default)]
    struct FakeOperations {
        documents: HashMap<String, Document>,
        fail_install: bool,
        fail_rollback: bool,
        fail_stage: bool,
        fail_move_current: bool,
        fail_temp_delete: bool,
        fail_backup_delete: bool,
        return_null_install: bool,
        create_backup_during_stage: bool,
        copy_backup_on_recovery: bool,
    }

    impl FakeOperations {
        fn put(&mut self, name: &str, bytes: &[u8]) {
            self.documents.insert(
                name.to_owned(),
                Document {
                    name: name.to_owned(),
                    bytes: bytes.to_vec(),
                },
            );
        }
    }

    impl AtomicReplaceOperations for FakeOperations {
        type Document = Document;

        fn find(&mut self, name: &str) -> Result<Option<Self::Document>, String> {
            Ok(self.documents.get(name).cloned())
        }

        fn validate(
            &mut self,
            document: &Self::Document,
            _logical_name: &str,
        ) -> Result<(), String> {
            if document.bytes.len() != 3 {
                return Err("injected invalid document contents".to_owned());
            }
            Ok(())
        }

        fn create_and_write(
            &mut self,
            name: &str,
            bytes: &[u8],
        ) -> Result<Option<Self::Document>, String> {
            if self.fail_stage {
                return Err("injected stage failure".to_owned());
            }
            let document = Document {
                name: name.to_owned(),
                bytes: bytes.to_vec(),
            };
            self.documents.insert(name.to_owned(), document.clone());
            if self.create_backup_during_stage {
                self.put(&format!("{TARGET}.bak"), &[7, 7, 7]);
            }
            Ok(Some(document))
        }

        fn rename(
            &mut self,
            document: &Self::Document,
            new_name: &str,
        ) -> Result<Option<Self::Document>, String> {
            if new_name == format!("{TARGET}.bak")
                && document.name == TARGET
                && self.fail_move_current
            {
                return Err("injected original-to-backup failure".to_owned());
            }
            if new_name == TARGET && document.name.ends_with(".tmp") && self.return_null_install {
                return Ok(None);
            }
            if new_name == TARGET && document.name.ends_with(".tmp") && self.fail_install {
                return Err("injected install failure".to_owned());
            }
            if new_name == TARGET && document.name.ends_with(".bak") && self.fail_rollback {
                return Err("injected rollback failure".to_owned());
            }
            if new_name == TARGET
                && document.name.ends_with(".bak")
                && self.copy_backup_on_recovery
            {
                let copied = Document {
                    name: new_name.to_owned(),
                    bytes: document.bytes.clone(),
                };
                self.documents.insert(new_name.to_owned(), copied.clone());
                return Ok(Some(copied));
            }
            self.documents.remove(&document.name);
            let renamed = Document {
                name: new_name.to_owned(),
                bytes: document.bytes.clone(),
            };
            self.documents.insert(new_name.to_owned(), renamed.clone());
            Ok(Some(renamed))
        }

        fn delete(&mut self, document: &Self::Document) -> Result<(), String> {
            if document.name.ends_with(".tmp") && self.fail_temp_delete {
                return Err("injected stale-temp cleanup failure".to_owned());
            }
            if document.name.ends_with(".bak") && self.fail_backup_delete {
                return Err("injected stale-backup cleanup failure".to_owned());
            }
            self.documents.remove(&document.name);
            Ok(())
        }

        fn delete_quietly(&mut self, document: &Self::Document) {
            if document.name.ends_with(".tmp") && self.fail_temp_delete {
                return;
            }
            self.documents.remove(&document.name);
        }
    }

    #[test]
    fn successful_replacement_publishes_new_document_and_removes_backup() {
        let mut operations = FakeOperations::default();
        operations.put(TARGET, OLD);
        replace(&mut operations, TARGET, NEW).unwrap();
        assert_eq!(operations.documents[TARGET].bytes, NEW);
        assert!(!operations.documents.contains_key(&format!("{TARGET}.bak")));
        assert!(!operations.documents.contains_key(&format!("{TARGET}.tmp")));
    }

    #[test]
    fn failed_install_rolls_back_to_previous_complete_file() {
        let mut operations = FakeOperations {
            fail_install: true,
            ..FakeOperations::default()
        };
        operations.put(TARGET, OLD);
        assert_eq!(
            replace(&mut operations, TARGET, NEW).unwrap_err(),
            "injected install failure"
        );
        assert_eq!(operations.documents[TARGET].bytes, OLD);
        assert!(!operations.documents.contains_key(&format!("{TARGET}.bak")));
        assert!(!operations.documents.contains_key(&format!("{TARGET}.tmp")));
    }

    #[test]
    fn failed_rollback_keeps_backup_and_temporary_document_recoverable() {
        let mut operations = FakeOperations {
            fail_install: true,
            fail_rollback: true,
            ..FakeOperations::default()
        };
        operations.put(TARGET, OLD);
        let error = replace(&mut operations, TARGET, NEW).unwrap_err();
        assert!(error.contains("injected install failure"));
        assert!(error.contains("injected rollback failure"));
        assert!(operations.documents.contains_key(&format!("{TARGET}.bak")));
        assert!(operations.documents.contains_key(&format!("{TARGET}.tmp")));
        operations.documents.remove(&format!("{TARGET}.tmp"));
        operations.fail_install = false;
        operations.fail_rollback = false;
        recover(&mut operations, TARGET).unwrap();
        assert_eq!(operations.documents[TARGET].bytes, OLD);
        assert!(!operations.documents.contains_key(&format!("{TARGET}.bak")));
    }

    #[test]
    fn staging_failure_leaves_original_untouched() {
        let mut operations = FakeOperations {
            fail_stage: true,
            ..FakeOperations::default()
        };
        operations.put(TARGET, OLD);
        assert_eq!(
            replace(&mut operations, TARGET, NEW).unwrap_err(),
            "injected stage failure"
        );
        assert_eq!(operations.documents[TARGET].bytes, OLD);
    }

    #[test]
    fn recovery_rejects_target_and_backup_pair_without_changing_either() {
        let mut operations = FakeOperations::default();
        operations.put(TARGET, &[9, 9, 9]);
        operations.put(&format!("{TARGET}.bak"), OLD);
        assert!(recover(&mut operations, TARGET)
            .unwrap_err()
            .contains("Both the save file and its recovery backup exist"));
        assert_eq!(operations.documents[TARGET].bytes, &[9, 9, 9]);
        assert_eq!(operations.documents[&format!("{TARGET}.bak")].bytes, OLD);
    }

    #[test]
    fn recovery_rejects_provider_copy_that_leaves_backup_behind() {
        let mut operations = FakeOperations {
            copy_backup_on_recovery: true,
            ..FakeOperations::default()
        };
        operations.put(&format!("{TARGET}.bak"), OLD);
        assert!(recover(&mut operations, TARGET)
            .unwrap_err()
            .contains("Both the save file and its recovery backup exist"));
        assert_eq!(operations.documents[TARGET].bytes, OLD);
        assert_eq!(operations.documents[&format!("{TARGET}.bak")].bytes, OLD);
    }

    #[test]
    fn replacement_rejects_truncated_target_before_staging() {
        let mut operations = FakeOperations::default();
        operations.put(TARGET, &[1]);
        assert_eq!(
            replace(&mut operations, TARGET, NEW).unwrap_err(),
            "injected invalid document contents"
        );
        assert_eq!(operations.documents[TARGET].bytes, &[1]);
        assert!(!operations.documents.contains_key(&format!("{TARGET}.tmp")));
    }

    #[test]
    fn recovery_rejects_truncated_backup_without_renaming_it() {
        let mut operations = FakeOperations::default();
        operations.put(&format!("{TARGET}.bak"), &[1]);
        assert_eq!(
            recover(&mut operations, TARGET).unwrap_err(),
            "injected invalid document contents"
        );
        assert!(!operations.documents.contains_key(TARGET));
        assert_eq!(operations.documents[&format!("{TARGET}.bak")].bytes, &[1]);
    }

    #[test]
    fn recovery_restores_backup_and_is_idempotent() {
        let mut operations = FakeOperations::default();
        operations.put(&format!("{TARGET}.bak"), OLD);
        recover(&mut operations, TARGET).unwrap();
        recover(&mut operations, TARGET).unwrap();
        assert_eq!(operations.documents[TARGET].bytes, OLD);
        assert!(!operations.documents.contains_key(&format!("{TARGET}.bak")));
    }

    #[test]
    fn failure_to_move_original_keeps_original_and_cleans_stage() {
        let mut operations = FakeOperations {
            fail_move_current: true,
            ..FakeOperations::default()
        };
        operations.put(TARGET, OLD);
        assert_eq!(
            replace(&mut operations, TARGET, NEW).unwrap_err(),
            "injected original-to-backup failure"
        );
        assert_eq!(operations.documents[TARGET].bytes, OLD);
        assert!(!operations.documents.contains_key(&format!("{TARGET}.tmp")));
    }

    #[test]
    fn stale_temporary_cleanup_failure_does_not_touch_original() {
        let mut operations = FakeOperations {
            fail_temp_delete: true,
            ..FakeOperations::default()
        };
        operations.put(TARGET, OLD);
        operations.put(&format!("{TARGET}.tmp"), &[9]);
        assert_eq!(
            replace(&mut operations, TARGET, NEW).unwrap_err(),
            "injected stale-temp cleanup failure"
        );
        assert_eq!(operations.documents[TARGET].bytes, OLD);
        assert!(operations.documents.contains_key(&format!("{TARGET}.tmp")));
    }

    #[test]
    fn ambiguous_target_and_backup_are_preserved_without_starting_replacement() {
        let mut operations = FakeOperations::default();
        operations.put(TARGET, OLD);
        operations.put(&format!("{TARGET}.bak"), &[8]);
        assert!(replace(&mut operations, TARGET, NEW)
            .unwrap_err()
            .contains("Both the save file and its recovery backup exist"));
        assert_eq!(operations.documents[TARGET].bytes, OLD);
        assert_eq!(operations.documents[&format!("{TARGET}.bak")].bytes, &[8]);
        assert!(!operations.documents.contains_key(&format!("{TARGET}.tmp")));
    }

    #[test]
    fn backup_appearing_during_staging_is_preserved_and_aborts_replacement() {
        let mut operations = FakeOperations {
            create_backup_during_stage: true,
            ..FakeOperations::default()
        };
        operations.put(TARGET, OLD);
        assert!(replace(&mut operations, TARGET, NEW)
            .unwrap_err()
            .contains("Both the save file and its recovery backup exist"));
        assert_eq!(operations.documents[TARGET].bytes, OLD);
        assert_eq!(operations.documents[&format!("{TARGET}.bak")].bytes, &[7, 7, 7]);
        assert!(!operations.documents.contains_key(&format!("{TARGET}.tmp")));
    }

    #[test]
    fn backup_cleanup_failure_reports_installed_save_and_preserves_backup() {
        let mut operations = FakeOperations {
            fail_backup_delete: true,
            ..FakeOperations::default()
        };
        operations.put(TARGET, OLD);
        assert!(replace(&mut operations, TARGET, NEW)
            .unwrap_err()
            .contains("new save was installed"));
        assert_eq!(operations.documents[TARGET].bytes, NEW);
        assert_eq!(operations.documents[&format!("{TARGET}.bak")].bytes, OLD);
    }

    #[test]
    fn null_install_result_rolls_back_original() {
        let mut operations = FakeOperations {
            return_null_install: true,
            ..FakeOperations::default()
        };
        operations.put(TARGET, OLD);
        assert_eq!(
            replace(&mut operations, TARGET, NEW).unwrap_err(),
            "Storage provider could not finalize the new save."
        );
        assert_eq!(operations.documents[TARGET].bytes, OLD);
        assert!(!operations.documents.contains_key(&format!("{TARGET}.bak")));
        assert!(!operations.documents.contains_key(&format!("{TARGET}.tmp")));
    }
}
