INSERT INTO FUNCTION null('s String') PARTITION BY s VALUES ('x', /* don't */ 1) FORMAT CSV
x
