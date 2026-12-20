SELECT 1, .5, .5e3, .5E-3, .5e+3, .5_0, (.5);
SELECT * FROM db.2024_events;
SELECT * FROM `db`.2024_events;
SELECT * FROM db /* c */ . 2024_events;
SELECT (1, 2).1a, [1].1a, 1.5 .1a;
-- housemartin:irreversible
