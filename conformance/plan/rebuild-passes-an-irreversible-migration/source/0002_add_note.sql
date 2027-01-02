ALTER TABLE trades ADD COLUMN note String;
-- housemartin:down
ALTER TABLE trades DROP COLUMN note;
