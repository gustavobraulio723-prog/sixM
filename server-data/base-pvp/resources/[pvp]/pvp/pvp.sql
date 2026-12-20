CREATE TABLE IF NOT EXISTS `pvp_stats` (
  `identifier` varchar(64) NOT NULL,
  `name` varchar(64) NOT NULL DEFAULT '',
  `kills` int(11) NOT NULL DEFAULT 0,
  `deaths` int(11) NOT NULL DEFAULT 0,
  `wins` int(11) NOT NULL DEFAULT 0,
  `matches` int(11) NOT NULL DEFAULT 0,
  PRIMARY KEY (`identifier`)
);
