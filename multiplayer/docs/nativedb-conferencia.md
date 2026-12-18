# Conferência das nativas contra o NativeDB do ViceHook

Gerado por `python3 tools/conferir_args.py`. Dados: GTA VI NativeDB (ScriptHook VI) como o ViceHook publica, CC BY 4.0 (tools/data/LICENSE-vicehook-nativedb).

Menos células que o NativeDB: inofensivo hoje (call_native zera as 32 células, então o que falta vai como 0/false), mas deve ficar explícito.

```
carro.rs:624 TASK_JUMP [corroborated]: passamos 2 celula(s), o NativeDB diz 3 (entity, bool)
carro.rs:687 GET_ENTITY_VELOCITY [verified-descriptive]: o NativeDB chama de VI_GET_ENTITY_BONE_POSITION_PACKED
carro.rs:1022 REQUEST_MODEL [corroborated]: passamos 1 celula(s), o NativeDB diz 2 (uint, bool)
clima.rs:317 GET_PREV_WEATHER [corroborated]: o NativeDB chama de GET_PREV_WEATHER_TYPE_HASH_NAME
clima.rs:318 GET_NEXT_WEATHER [corroborated]: o NativeDB chama de GET_NEXT_WEATHER_TYPE_HASH_NAME
dev.rs:406 GET_ENTITY_MAX_HEALTH [verified-high]: passamos 2 celula(s), o NativeDB diz 3 (entity, bool)
dev.rs:427 GET_ENTITY_MAX_HEALTH [verified-high]: passamos 2 celula(s), o NativeDB diz 3 (entity, bool)
dev.rs:456 GET_GROUND_Z [corroborated]: o NativeDB chama de GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD
dev.rs:530 GET_GROUND_Z [corroborated]: o NativeDB chama de GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD
hud.rs:318 CONVERSA_PARAR [guide]: o NativeDB chama de _STOP_ALL_SCRIPTED_CONVERSIONS
hud.rs:368 LIMPAR_OBJETIVO [guide]: o NativeDB chama de _UILOG_CLEAR_CACHED_OBJECTIVE
hud.rs:376 LIMPAR_PAUSEMAP [guide]: o NativeDB chama de _CLEAR_PAUSEMAP_COORDS
hud.rs:383 GPS_OFF [corroborated]: o NativeDB chama de SET_WAYPOINT_OFF
modelo.rs:525 REQUEST_MODEL [corroborated]: passamos 1 celula(s), o NativeDB diz 2 (uint, bool)
modelo.rs:545 REQUEST_MODEL [corroborated]: passamos 1 celula(s), o NativeDB diz 2 (uint, bool)
pvp.rs:715 GET_ENTITY_MAX_HEALTH [verified-high]: passamos 2 celula(s), o NativeDB diz 3 (entity, bool)
pvp.rs:1035 GET_ENTITY_MAX_HEALTH [verified-high]: passamos 2 celula(s), o NativeDB diz 3 (entity, bool)
spawn.rs:276 REQUEST_MODEL [corroborated]: passamos 1 celula(s), o NativeDB diz 2 (uint, bool)
zerado.rs:270 REMOVE_PED_WEAPONS_OF_TYPE [unnamed]: passamos 3 celula(s), o NativeDB diz 4 (entity, int, any)
zerado.rs:279 SPECIAL_ABILITY_DEACTIVATE [guide]: o NativeDB chama de _SPECIAL_ABILITY_SET_DISABLED
zerado.rs:333 SPECIAL_ABILITY_DEACTIVATE [guide]: o NativeDB chama de _SPECIAL_ABILITY_SET_DISABLED
253 chamadas conferidas, 21 com diferenca
```
