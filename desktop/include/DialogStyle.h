#pragma once

#include <QLatin1String>
#include <QString>
#include <initializer_list>

namespace DialogStyle {

// A disabled push button must look disabled (Phase 12F-b R-11). Accent buttons are styled
// by object name, and an `#id` rule outranks a plain `:disabled` rule, so each accent id
// needs its own `:disabled` selector. Append this after the dialog's other button rules.
inline QString disabledButtons(std::initializer_list<const char*> accentIds = {})
{
    QString selectors = QStringLiteral("QPushButton:disabled");
    for (const char* id : accentIds)
        selectors += QStringLiteral(", QPushButton#%1:disabled").arg(QLatin1String(id));
    return selectors
        + QStringLiteral(" { background-color: #161B22; color: #6E7681; border: 1px solid #30363D; }");
}

} // namespace DialogStyle
