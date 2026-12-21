import QtQuick

import org.kde.kirigami as Kirigami
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.plasmoid
import org.kde.plasma.workspace.dbus as DBus

PlasmoidItem {
    id: root

    readonly property string service: "dev.camora.BudsTray"
    readonly property string path: "/dev/camora/BudsTray"
    readonly property string iface: "dev.camora.BudsTray1"

    readonly property bool running: watcher.registered
    // Plasma's property map can't decode structs pushed in PropertiesChanged, so re-read with GetAll.
    property var buds: ({})
    readonly property bool connected: running && buds.Connected === true
    readonly property bool trayHeading: (Plasmoid.containmentDisplayHints & PlasmaCore.Types.ContainmentDrawsPlasmoidHeading) !== 0
    property int page: 0
    property bool fitShown: false

    switchWidth: Kirigami.Units.gridUnit * 15
    switchHeight: Kirigami.Units.gridUnit * 14

    function setPage(index: int): void {
        page = page === index ? 0 : index;
    }

    function fetch(): void {
        DBus.SessionBus.asyncCall({
            service,
            path,
            iface: "org.freedesktop.DBus.Properties",
            member: "GetAll",
            arguments: [iface]
        }, reply => buds = unwrap(reply), reply => console.warn("GetAll", reply.error.message));
    }

    function call(member: string, args: var, onFail: var): void {
        DBus.SessionBus.asyncCall({
            service,
            path,
            iface,
            member,
            arguments: args
        }, () => {}, reply => {
            console.warn(member, reply.error.message);
            onFail();
        });
    }

    // Strings nested in D-Bus structs, and some top-level ones, arrive as { value }.
    function unwrap(v: var): var {
        if (v !== null && typeof v === "object") {
            if (typeof v.length === "number") {
                const list = [];
                for (let i = 0; i < v.length; i++) {
                    list.push(unwrap(v[i]));
                }
                return list;
            }
            if ("value" in v) {
                return unwrap(v.value);
            }
            const out = {};
            for (const k of Object.keys(v)) {
                out[k] = unwrap(v[k]);
            }
            return out;
        }
        return v;
    }

    function levelRows(): list<string> {
        const levels = [["Left", buds.Left, buds.LeftCharging, buds.LeftLastSeen], ["Right", buds.Right, buds.RightCharging, buds.RightLastSeen], ["Case", buds.Case, buds.CaseCharging, buds.CaseLastSeen]];
        return levels.filter(l => l[1] >= 0).map(l => `${l[0]} ${l[1]}%${l[2] ? ", charging" : ""}${l[3] ? " (last seen)" : ""}`);
    }

    DBus.DBusServiceWatcher {
        id: watcher
        busType: DBus.BusType.Session
        watchedService: root.service
        onRegisteredChanged: {
            if (registered) {
                root.fetch();
            } else {
                root.buds = {};
            }
        }
        Component.onCompleted: if (registered) {
            root.fetch();
        }
    }

    DBus.SignalWatcher {
        busType: DBus.BusType.Session
        service: root.service
        path: root.path
        iface: "org.freedesktop.DBus.Properties"

        function dbusPropertiesChanged(): void {
            refresh.restart();
        }
    }

    Timer {
        id: refresh
        interval: 50
        onTriggered: root.fetch()
    }

    Plasmoid.contextualActions: [
        PlasmaCore.Action {
            text: "Devices"
            icon.name: "computer-laptop-symbolic"
            priority: PlasmaCore.Action.HighPriority
            visible: root.connected && root.expanded && root.trayHeading
            checkable: true
            checked: root.page === 1
            onTriggered: root.setPage(1)
        },
        PlasmaCore.Action {
            text: "Gestures"
            icon.name: "transform-browse-symbolic"
            priority: PlasmaCore.Action.HighPriority
            visible: root.connected && root.expanded && root.trayHeading
            checkable: true
            checked: root.page === 3
            onTriggered: root.setPage(3)
        },
        PlasmaCore.Action {
            text: "Settings"
            icon.name: "view-media-equalizer-symbolic"
            priority: PlasmaCore.Action.HighPriority
            visible: root.connected && root.expanded && root.trayHeading
            checkable: true
            checked: root.page === 2
            onTriggered: root.setPage(2)
        }
    ]

    Plasmoid.title: buds.Model || buds.Name || "Earbuds"

    onExpandedChanged: if (!root.expanded) {
        page = 0;
        fitShown = false;
    }

    Plasmoid.icon: "headphones-symbolic"
    Plasmoid.status: connected ? PlasmaCore.Types.ActiveStatus : Plasmoid.configuration.hideWhenDisconnected ? PlasmaCore.Types.HiddenStatus : PlasmaCore.Types.PassiveStatus

    toolTipMainText: buds.Name || "Earbuds"
    toolTipSubText: {
        if (!running) {
            return "Service not running";
        }
        const rows = levelRows();
        return connected ? rows.join("\n") : ["Not connected", ...rows].join("\n");
    }

    readonly property var barLevel: {
        if (!connected) {
            return buds.Case >= 0 ? [buds.Case, false] : null;
        }
        const live = [[buds.Left, buds.LeftCharging, buds.LeftLastSeen], [buds.Right, buds.RightCharging, buds.RightLastSeen]].filter(b => b[0] >= 0 && !b[2]);
        return live.length ? live.reduce((a, b) => b[0] < a[0] ? b : a) : null;
    }

    compactRepresentation: MouseArea {
        id: compact
        readonly property real bar: Math.max(2, Math.round(height / 10))
        hoverEnabled: true
        opacity: root.connected ? 1 : 0.5
        onClicked: root.expanded = !root.expanded

        Kirigami.Icon {
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.top: parent.top
            height: parent.height - compact.bar * 2
            width: height
            source: Plasmoid.icon
            active: compact.containsMouse
        }

        Rectangle {
            anchors.bottom: parent.bottom
            width: parent.width
            height: compact.bar
            radius: height / 2
            visible: root.barLevel !== null
            color: Qt.alpha(Kirigami.Theme.textColor, 0.3)

            Rectangle {
                width: root.barLevel ? Math.max(height, parent.width * root.barLevel[0] / 100) : 0
                height: parent.height
                radius: parent.radius
                color: root.barLevel?.[1] ? Kirigami.Theme.positiveTextColor : root.barLevel?.[0] <= 20 ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.textColor
            }
        }
    }

    fullRepresentation: FullRepresentation {
        plasmoidItem: root
    }
}
