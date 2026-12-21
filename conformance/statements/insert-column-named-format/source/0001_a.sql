INSERT INTO t SELECT `format` FROM f;
INSERT INTO t SELECT 'x' AS `format`;
INSERT INTO f (`format`) VALUES ('x');
-- housemartin:irreversible
