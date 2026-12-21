CREATE TABLE a (x UInt8) ENGINE = Memory;
CREATE TABLE b (x UInt8) ENGINE = Memory;
-- Only a comment stands here, so it belongs to no statement.
-- housemartin:down
-- Remove the second table first.
DROP TABLE b;
DROP TABLE a;
