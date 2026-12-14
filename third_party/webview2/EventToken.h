// Substituto mínimo do EventToken.h do Windows SDK (o MinGW não traz este arquivo).
#pragma once
#ifndef __eventtoken_h__
#define __eventtoken_h__
typedef struct EventRegistrationToken {
    __int64 value;
} EventRegistrationToken;
#endif
