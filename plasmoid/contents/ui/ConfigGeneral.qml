import QtQuick.Controls as QQC2

import org.kde.kcmutils as KCM
import org.kde.kirigami as Kirigami

KCM.SimpleKCM {
    property alias cfg_hideWhenDisconnected: hide.checked

    Kirigami.FormLayout {
        QQC2.CheckBox {
            id: hide
            Kirigami.FormData.label: "Visibility:"
            text: "Hide when no earbuds are connected"
        }
    }
}
