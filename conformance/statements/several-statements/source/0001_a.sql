CREATE TABLE t
(
    a UInt8
)
ENGINE = Memory;
ALTER TABLE t ADD COLUMN b UInt8;
INSERT INTO t VALUES (1, 2);
-- housemartin:irreversible
