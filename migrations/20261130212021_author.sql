ALTER TABLE items ADD COLUMN author TEXT CHECK (author IS NULL OR length(author) <= 32);
