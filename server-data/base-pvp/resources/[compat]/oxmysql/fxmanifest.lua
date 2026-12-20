-- multiSIX: banco de dados embutido (SQLite) com a mesma API do oxmysql, mysql-async e ghmattimysql.
-- Não precisa instalar MariaDB: o banco fica no arquivo database.sqlite ao lado da pasta resources.
-- Escrito do zero para o multiSIX (não é o código do oxmysql).
fx_version 'cerulean'
game 'gta5'
lua54 'yes'
name 'oxmysql'
description 'multiSIX: banco embutido com a API do oxmysql / mysql-async / ghmattimysql'
version '2.13.0'
provide 'mysql-async'
provide 'ghmattimysql'
server_script 'server.lua'
files { 'lib/MySQL.lua' }
