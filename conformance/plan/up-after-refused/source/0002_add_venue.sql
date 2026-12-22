ALTER TABLE trades ADD COLUMN venue String;
-- housemartin:down
ALTER TABLE trades DROP COLUMN venue;
