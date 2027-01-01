ALTER TABLE trades ADD COLUMN note Nullable(String);
-- housemartin:down
ALTER TABLE trades DROP COLUMN note;
