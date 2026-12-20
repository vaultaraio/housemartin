INSERT INTO t SELECT 1;
INSERT INTO t WITH 1 AS x SELECT x;
INSERT INTO t (a, b) SELECT 1, 2;
INSERT INTO t (a) SELECT format FROM f;
-- housemartin:irreversible
