-- Increases with each change, to notice when two people edit the same object.
ALTER TABLE object ADD COLUMN version INTEGER NOT NULL DEFAULT 1;
