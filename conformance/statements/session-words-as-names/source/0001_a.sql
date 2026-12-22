SELECT use, set, temporary FROM t;
SELECT set FROM t;
SELECT temporary FROM t;
SELECT 1 AS use, 2 AS set, 3 AS temporary;
CREATE TABLE use (set UInt8, temporary UInt8) ENGINE = Memory;
CREATE TABLE temporary (id UInt64) ENGINE = Memory;
DROP TABLE set;
RENAME TABLE use TO set;
-- housemartin:irreversible
