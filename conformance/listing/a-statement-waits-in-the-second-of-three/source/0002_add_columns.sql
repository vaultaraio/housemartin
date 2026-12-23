ALTER TABLE trades ADD COLUMN note String;
ALTER TABLE trades ADD COLUMN venue String;
-- housemartin:down
ALTER TABLE trades DROP COLUMN venue;
ALTER TABLE trades DROP COLUMN note;
