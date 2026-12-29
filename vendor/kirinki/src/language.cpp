// Copyright (c) 2026 Feanor Labs. Apache-2.0. Extracted from kirinki_c_api.cpp for Ditto.
#include "kirinki.h"
#include <string>
#include <cctype>

KIRINKI_API kirinki_language_t kirinki_language_from_code(const char* iso_code) {
    if (iso_code == nullptr || iso_code[0] == '\0') {
        return KIRINKI_LANG_AUTO;
    }
    std::string norm;
    for (const char* p = iso_code; *p != '\0'; ++p) {
        const unsigned char c = static_cast<unsigned char>(*p);
        if (std::isspace(c)) continue;
        if (*p == '-' || *p == '_') break;  // Accept BCP-47 tags like "en-US", "zh-Hans"
        norm.push_back(static_cast<char>(std::tolower(c)));
    }
    if (norm.empty() || norm == "auto") return KIRINKI_LANG_AUTO;
    if (norm == "en") return KIRINKI_LANG_EN;
    if (norm == "es") return KIRINKI_LANG_ES;
    if (norm == "fr") return KIRINKI_LANG_FR;
    if (norm == "de") return KIRINKI_LANG_DE;
    if (norm == "it") return KIRINKI_LANG_IT;
    if (norm == "pt") return KIRINKI_LANG_PT;
    if (norm == "pl") return KIRINKI_LANG_PL;
    if (norm == "zh") return KIRINKI_LANG_ZH;
    if (norm == "ja") return KIRINKI_LANG_JA;
    if (norm == "ko") return KIRINKI_LANG_KO;
    if (norm == "ar") return KIRINKI_LANG_AR;
    if (norm == "vi") return KIRINKI_LANG_VI;
    return KIRINKI_LANG_INVALID;
}

KIRINKI_API int32_t kirinki_language_prompt_token_id(kirinki_language_t lang) {
    switch (lang) {
        case KIRINKI_LANG_AUTO: return 21;
        case KIRINKI_LANG_EN:   return 62;
        case KIRINKI_LANG_ES:   return 169;
        case KIRINKI_LANG_FR:   return 69;
        case KIRINKI_LANG_DE:   return 76;
        case KIRINKI_LANG_IT:   return 97;
        case KIRINKI_LANG_PT:   return 149;
        case KIRINKI_LANG_PL:   return 148;
        case KIRINKI_LANG_ZH:   return 50;
        case KIRINKI_LANG_JA:   return 98;
        case KIRINKI_LANG_KO:   return 110;
        case KIRINKI_LANG_AR:   return 28;
        case KIRINKI_LANG_VI:   return 194;
        default:                return -1;
    }
}
