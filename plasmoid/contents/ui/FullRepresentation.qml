pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts

import org.kde.kirigami as Kirigami
import org.kde.plasma.components as PlasmaComponents3
import org.kde.plasma.extras as PlasmaExtras

PlasmaExtras.Representation {
    id: root

    required property var plasmoidItem
    readonly property var buds: plasmoidItem.buds
    readonly property bool connected: plasmoidItem.connected

    // Optimistic requests by key: { expected, read, deadline, section, error }.
    property var pending: ({})
    property var errors: ({})
    property var held: ({})
    property string lastStrength: ""
    property int tab: plasmoidItem.page ?? 0
    property string ringing: ""
    property string ringConfirm: ""

    // A codec change drops the link, so the last layout stays up while the buds reconnect.
    readonly property bool reconnecting: "toggle:ldac" in pending
    readonly property bool showHeld: !connected && reconnecting && held.Name !== undefined
    readonly property bool showLayout: connected || showHeld
    readonly property var view: showHeld ? held : buds

    readonly property var toggles: view.Toggles ?? ({})
    readonly property var devices: view.Devices ?? []
    readonly property bool hasLevels: [view.Left, view.Right, view.Case].some(p => p >= 0)
    readonly property bool dualOn: effective("toggle:dual", toggles.dual === true)
    readonly property var presets: view.EqPresets ?? []
    readonly property var customEq: view.CustomEq ?? []
    readonly property var gestures: view.Gestures ?? []
    readonly property var gestureDevices: gestures.map(g => g[0]).filter((d, i, all) => all.indexOf(d) === i).sort()
    readonly property var gestureKinds: gestures.map(g => g[2]).filter((k, i, all) => all.indexOf(k) === i)
    readonly property var budFirmware: view.BudFirmware ?? ({})
    readonly property var serials: view.Serials ?? ({})
    readonly property var info: {
        const [left, right] = [budFirmware.left, budFirmware.right];
        const perBud = (label, l, r) => l && r && l !== r ? [[`${label} (left)`, l], [`${label} (right)`, r]] : [[label, l ?? r]];
        const model = view.ModelId ? `${view.Model || view.Name} (${view.ModelId})` : view.Model;
        return [["Model", model], ["Address", view.Address], ...perBud("Firmware", left ?? view.Firmware, right), ...perBud("Serial", serials.left, serials.right)].filter(r => r[1]);
    }
    readonly property var ultra: view.UltraBass ?? [false, false, 0]
    readonly property bool showBands: effective("eq", view.EqPreset ?? "") === "Custom" && customEq.length > 0
    readonly property bool fitBusy: view.Fit === "testing" || "fit" in pending

    readonly property var primaries: [
        {
            id: "anc",
            text: "ANC"
        },
        {
            id: "transparency",
            text: "Transparency"
        },
        {
            id: "off",
            text: "Off"
        }
    ].filter(p => p.id === "anc" ? strengths.length > 0 : (view.AncModes ?? []).includes(p.id))
    readonly property var strengthLabels: ({
            "adaptive": "Adaptive",
            "high": "High",
            "mid": "Mid",
            "low": "Low"
        })
    readonly property var strengths: ["adaptive", "high", "mid", "low"].filter(m => (view.AncModes ?? []).includes(m))
    readonly property string ancNow: effective("anc", view.Anc ?? "")
    readonly property string primary: strengths.includes(ancNow) ? "anc" : ancNow

    readonly property int margin: Kirigami.Units.largeSpacing
    readonly property int sliderLabelWidth: Kirigami.Units.gridUnit * 4.5
    readonly property int sliderValueWidth: Kirigami.Units.gridUnit * 3

    implicitWidth: Kirigami.Units.gridUnit * 18
    implicitHeight: Math.min(Kirigami.Units.gridUnit * 38, (header.visible ? header.height : 0) + content.implicitHeight + margin * 2)
    Layout.minimumWidth: implicitWidth
    Layout.preferredWidth: implicitWidth
    Layout.minimumHeight: implicitHeight
    Layout.preferredHeight: implicitHeight
    collapseMarginsHint: true

    onAncNowChanged: if (strengths.includes(ancNow)) {
        lastStrength = ancNow;
    }
    onBudsChanged: {
        if (connected) {
            held = buds;
        }
        settle();
    }

    function effective(key: string, live: var): var {
        return key in pending ? pending[key].expected : live;
    }

    function request(r: var): void {
        const next = Object.assign({}, pending);
        next[r.key] = {
            expected: r.expected,
            read: r.read,
            deadline: Date.now() + (r.ms ?? 5000),
            section: r.section,
            error: r.error
        };
        pending = next;
        fail(null, r.section, "");
        plasmoidItem.call(r.call[0], r.call[1], () => fail(r.key, r.section, r.error));
    }

    function fail(key: var, section: string, text: string): void {
        if (key !== null && !(key in pending)) {
            return;
        }
        if (key !== null) {
            const next = Object.assign({}, pending);
            delete next[key];
            pending = next;
        }
        const next = Object.assign({}, errors);
        if (text === "") {
            delete next[section];
        } else {
            next[section] = {
                text,
                until: Date.now() + 8000
            };
        }
        errors = next;
    }

    function settle(): void {
        const now = Date.now();
        for (const key of Object.keys(pending)) {
            const p = pending[key];
            if (connected && p.read() === p.expected) {
                const next = Object.assign({}, pending);
                delete next[key];
                pending = next;
            } else if (now > p.deadline) {
                fail(key, p.section, p.error);
            }
        }
        const live = {};
        for (const section of Object.keys(errors)) {
            if (errors[section].until > now) {
                live[section] = errors[section];
            }
        }
        if (Object.keys(live).length !== Object.keys(errors).length) {
            errors = live;
        }
    }

    function setAnc(mode: string): void {
        request({
            key: "anc",
            expected: mode,
            read: () => buds.Anc,
            section: "noise",
            error: "Couldn't change ANC",
            call: ["SetAnc", [mode]]
        });
    }

    function setPrimary(id: string): void {
        setAnc(id === "anc" ? (lastStrength || strengths[0]) : id);
    }

    function setToggle(key: string, label: string, on: bool): void {
        request({
            key: `toggle:${key}`,
            expected: on,
            read: () => buds.Toggles?.[key],
            ms: key === "ldac" ? 15000 : 5000,
            section: key === "dual" ? "devices" : "settings",
            error: `Couldn't change ${label}`,
            call: ["SetToggle", [key, on]]
        });
    }

    function setPreset(name: string): void {
        request({
            key: "eq",
            expected: name,
            read: () => buds.EqPreset,
            section: "settings",
            error: "Couldn't change equalizer",
            call: ["SetEqPreset", [name]]
        });
    }

    function setBand(kind: int, gain: real): void {
        request({
            key: `band:${kind}`,
            expected: gain,
            read: () => buds.CustomEq?.find(b => b[0] === kind)?.[1],
            section: "settings",
            error: "Couldn't change equalizer",
            call: ["SetCustomEqGain", [kind, gain]]
        });
    }

    function ultraPosition(u: var): int {
        return u?.[1] ? u[2] / 2 : 0;
    }

    function setUltra(position: int): void {
        request({
            key: "ultra",
            expected: position,
            read: () => ultraPosition(buds.UltraBass),
            section: "settings",
            error: "Couldn't change ultra bass",
            call: ["SetUltraBass", position === 0 ? [false, Math.max(ultra[2], 2)] : [true, position * 2]]
        });
    }

    function setGesture(device: int, kind: int, action: int): void {
        request({
            key: `gesture:${device}:${kind}`,
            expected: action,
            read: () => buds.Gestures?.find(g => g[0] === device && g[2] === kind)?.[3],
            section: "gestures",
            error: "Couldn't change gesture",
            call: ["SetGesture", [device, kind, action]]
        });
    }

    function setDevice(address: string, on: bool): void {
        request({
            key: `device:${address}`,
            expected: on,
            read: () => buds.Devices?.find(d => d[3] === address)?.[1],
            ms: 10000,
            section: "devices",
            error: "Couldn't change device",
            call: ["ConnectDevice", [address, on]]
        });
    }

    function testFit(): void {
        plasmoidItem.fitShown = true;
        request({
            key: "fit",
            expected: true,
            read: () => buds.Fit === "testing",
            section: "fit",
            error: "Couldn't check fit",
            call: ["TestFit", []]
        });
    }

    function askRing(bud: string): void {
        ringConfirm = bud;
    }

    function ring(bud: string, on: bool): void {
        ringConfirm = "";
        ringing = on ? bud : "";
        plasmoidItem.call("Find", [bud, on], () => {
            ringing = "";
            fail(null, "find", "Couldn't ring earbuds");
        });
    }

    function isLive(percent: int, lastSeen: bool, state: string): bool {
        return state !== "" ? state !== "gone" && state !== "case" : percent >= 0 && !lastSeen;
    }

    function budHint(state: string): string {
        return ({
                "ear": "In ear",
                "case": "In case",
                "gone": "Not connected"
            })[state] ?? "";
    }

    function setTab(index: int): void {
        plasmoidItem.setPage(index);
    }

    function deviceIcon(name: string): string {
        return /pixel|iphone|galaxy|phone/i.test(name) ? "smartphone-symbolic" : "computer-symbolic";
    }

    component Battery: ColumnLayout {
        required property string name
        required property int percent
        required property bool charging
        required property bool lastSeen
        property string hint

        Layout.preferredWidth: Kirigami.Units.gridUnit * 5
        Layout.alignment: Qt.AlignTop
        spacing: 0
        opacity: lastSeen ? 0.6 : 1

        Kirigami.Icon {
            Layout.alignment: Qt.AlignHCenter
            implicitWidth: Kirigami.Units.iconSizes.medium
            implicitHeight: Kirigami.Units.iconSizes.medium
            source: `battery-${String(Math.round(percent / 10) * 10).padStart(3, "0")}${charging ? "-charging" : ""}-symbolic`
        }
        Kirigami.Heading {
            Layout.alignment: Qt.AlignHCenter
            level: 3
            text: `${percent}%`
        }
        PlasmaComponents3.Label {
            Layout.alignment: Qt.AlignHCenter
            text: name
            opacity: 0.7
        }
        PlasmaComponents3.Label {
            Layout.alignment: Qt.AlignHCenter
            visible: text !== ""
            text: hint
            color: Kirigami.Theme.disabledTextColor
            font: Kirigami.Theme.smallFont
        }
        HoverHandler {
            id: hover
        }
        PlasmaComponents3.ToolTip {
            visible: hover.hovered && lastSeen
            text: "Last seen"
        }
    }

    component BatteryRow: RowLayout {
        Layout.alignment: Qt.AlignHCenter
        spacing: Kirigami.Units.largeSpacing
        visible: root.hasLevels

        Battery {
            name: "Left"
            percent: root.view.Left ?? -1
            charging: root.view.LeftCharging ?? false
            lastSeen: root.view.LeftLastSeen ?? false
            hint: root.budHint(root.view.LeftState ?? "")
            visible: percent >= 0
        }
        Battery {
            name: "Right"
            percent: root.view.Right ?? -1
            charging: root.view.RightCharging ?? false
            lastSeen: root.view.RightLastSeen ?? false
            hint: root.budHint(root.view.RightState ?? "")
            visible: percent >= 0
        }
        Battery {
            name: "Case"
            percent: root.view.Case ?? -1
            charging: root.view.CaseCharging ?? false
            lastSeen: root.view.CaseLastSeen ?? false
            visible: percent >= 0
        }
    }

    component Section: PlasmaExtras.ListSectionHeader {
        Layout.fillWidth: true
    }

    component Row: RowLayout {
        Layout.fillWidth: true
        spacing: Kirigami.Units.smallSpacing
    }

    component Problem: Kirigami.InlineMessage {
        required property string section
        Layout.fillWidth: true
        type: Kirigami.MessageType.Error
        text: root.errors[section]?.text ?? ""
        visible: text !== ""
    }

    component Busy: PlasmaComponents3.BusyIndicator {
        visible: running
        implicitWidth: Kirigami.Units.iconSizes.small
        implicitHeight: Kirigami.Units.iconSizes.small
    }

    component SwitchRow: Row {
        required property string key
        required property string label
        readonly property bool busy: `toggle:${key}` in root.pending

        visible: key in root.toggles

        PlasmaComponents3.Label {
            Layout.fillWidth: true
            text: label
            wrapMode: Text.Wrap
        }
        Busy {
            running: parent.busy
        }
        PlasmaComponents3.Switch {
            Accessible.name: label
            enabled: !parent.busy
            checked: root.effective(`toggle:${key}`, root.toggles[key] === true)
            onToggled: root.setToggle(key, label, checked)
        }
    }

    component BandRow: Row {
        id: band
        required property int index
        readonly property var gains: root.customEq[index] ?? [index, 0]
        readonly property string key: `band:${gains[0]}`

        PlasmaComponents3.Label {
            Layout.preferredWidth: root.sliderLabelWidth
            text: ["Bass", "Mid", "Treble"][band.gains[0]] ?? ""
        }
        PlasmaComponents3.Slider {
            id: slider
            Layout.fillWidth: true
            from: -6
            to: 6
            stepSize: 1
            snapMode: PlasmaComponents3.Slider.SnapAlways
            value: root.effective(band.key, band.gains[1])
            onPressedChanged: if (!pressed && value !== band.gains[1]) {
                root.setBand(band.gains[0], value);
            }
        }
        PlasmaComponents3.Label {
            Layout.preferredWidth: root.sliderValueWidth
            horizontalAlignment: Text.AlignRight
            text: `${slider.value > 0 ? "+" : ""}${slider.value} dB`
        }
    }

    component UltraRow: Row {
        visible: root.ultra[0]

        PlasmaComponents3.Label {
            Layout.preferredWidth: root.sliderLabelWidth
            text: "Bass boost"
        }
        PlasmaComponents3.Slider {
            id: boost
            Layout.fillWidth: true
            from: 0
            to: 5
            stepSize: 1
            snapMode: PlasmaComponents3.Slider.SnapAlways
            value: root.effective("ultra", root.ultraPosition(root.ultra))
            onPressedChanged: if (!pressed && value !== root.ultraPosition(root.ultra)) {
                root.setUltra(value);
            }
        }
        PlasmaComponents3.Label {
            Layout.preferredWidth: root.sliderValueWidth
            horizontalAlignment: Text.AlignRight
            text: boost.value === 0 ? "Off" : boost.value
        }
    }

    function deviceName(id: int): string {
        return ({
                "2": "Left",
                "3": "Right",
                "4": "Case"
            })[id] ?? `Device ${id}`;
    }

    component GestureCell: Item {
        id: cell
        required property int device
        required property int kind
        readonly property var gesture: root.gestures.find(g => g[0] === device && g[2] === kind)
        readonly property string key: `gesture:${device}:${kind}`

        Layout.fillWidth: true
        Layout.preferredWidth: 1
        implicitHeight: combo.implicitHeight

        PlasmaComponents3.ComboBox {
            id: combo
            anchors.fill: parent
            visible: cell.gesture !== undefined
            model: cell.gesture ? cell.gesture[5].map(o => o[1]) : []
            currentIndex: cell.gesture ? cell.gesture[5].findIndex(o => o[0] === root.effective(cell.key, cell.gesture[3])) : -1
            onActivated: i => root.setGesture(cell.device, cell.kind, cell.gesture[5][i][0])
            popup.width: Math.max(width, Kirigami.Units.gridUnit * 12)

            PlasmaComponents3.ToolTip {
                visible: parent.hovered && !parent.popup.visible
                text: parent.currentText
            }
        }
        PlasmaComponents3.Label {
            anchors.centerIn: parent
            visible: cell.gesture === undefined
            text: "\u2013"
            color: Kirigami.Theme.disabledTextColor
        }
    }

    component FitRow: Row {
        required property string name
        required property string result
        readonly property var icons: ({
                "good": "dialog-ok-apply",
                "poor": "data-warning",
                "out": "dialog-question"
            })
        readonly property var words: ({
                "good": "Good",
                "poor": "Poor",
                "out": "Not in ear"
            })

        Kirigami.Icon {
            implicitWidth: Kirigami.Units.iconSizes.small
            implicitHeight: Kirigami.Units.iconSizes.small
            source: parent.icons[parent.result] ?? ""
        }
        PlasmaComponents3.Label {
            Layout.fillWidth: true
            text: name
        }
        PlasmaComponents3.Label {
            text: parent.words[parent.result] ?? ""
        }
    }

    component RingButton: PlasmaComponents3.Button {
        required property string bud
        required property bool live

        Layout.fillWidth: true
        Layout.preferredWidth: 1
        enabled: live
        text: `Ring ${bud}`
        onClicked: root.askRing(bud)

        PlasmaComponents3.ToolTip {
            visible: parent.hovered && !parent.live
            text: `${parent.bud.charAt(0).toUpperCase() + parent.bud.slice(1)} earbud is in the case or out of range`
        }
    }

    Timer {
        interval: 250
        repeat: true
        running: Object.keys(root.pending).length > 0 || Object.keys(root.errors).length > 0
        onTriggered: root.settle()
    }

    header: PlasmaExtras.PlasmoidHeading {
        id: header
        visible: root.showLayout && !(root.plasmoidItem.trayHeading ?? false)
        leftPadding: Kirigami.Units.largeSpacing
        rightPadding: Kirigami.Units.largeSpacing
        contentItem: RowLayout {
            spacing: 0

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 0

                Kirigami.Heading {
                    Layout.fillWidth: true
                    level: 3
                    elide: Text.ElideRight
                    text: root.view.Name ?? ""
                }
                PlasmaComponents3.Label {
                    Layout.fillWidth: true
                    visible: text !== ""
                    opacity: 0.7
                    elide: Text.ElideRight
                    text: root.view.Model && root.view.Model !== root.view.Name ? root.view.Model : ""
                }
            }
            PlasmaComponents3.ToolButton {
                icon.name: "computer-laptop-symbolic"
                text: "Devices"
                display: PlasmaComponents3.AbstractButton.IconOnly
                visible: !(root.plasmoidItem.trayHeading ?? false)
                checkable: true
                checked: root.tab === 1
                onClicked: root.setTab(1)

                PlasmaComponents3.ToolTip {
                    text: parent.text
                }
            }
            PlasmaComponents3.ToolButton {
                icon.name: "transform-browse-symbolic"
                text: "Gestures"
                display: PlasmaComponents3.AbstractButton.IconOnly
                visible: !(root.plasmoidItem.trayHeading ?? false)
                checkable: true
                checked: root.tab === 3
                onClicked: root.setTab(3)

                PlasmaComponents3.ToolTip {
                    text: parent.text
                }
            }
            PlasmaComponents3.ToolButton {
                icon.name: "view-media-equalizer-symbolic"
                text: "Settings"
                display: PlasmaComponents3.AbstractButton.IconOnly
                visible: !(root.plasmoidItem.trayHeading ?? false)
                checkable: true
                checked: root.tab === 2
                onClicked: root.setTab(2)

                PlasmaComponents3.ToolTip {
                    text: parent.text
                }
            }
        }
    }

    Component {
        id: mainPage

        ColumnLayout {
            spacing: Kirigami.Units.smallSpacing

            BatteryRow {}

            RowLayout {
                Layout.fillWidth: true
                visible: root.primaries.length > 0

                Section {
                    text: "Noise control"
                }
                Busy {
                    running: "anc" in root.pending
                }
            }
            PlasmaComponents3.TabBar {
                Layout.fillWidth: true
                visible: root.primaries.length > 0
                currentIndex: root.primaries.findIndex(p => p.id === root.primary)

                Repeater {
                    model: root.primaries
                    PlasmaComponents3.TabButton {
                        required property var modelData
                        text: modelData.text
                        onClicked: root.setPrimary(modelData.id)
                    }
                }
            }
            PlasmaComponents3.TabBar {
                Layout.fillWidth: true
                visible: root.primary === "anc"
                currentIndex: root.strengths.indexOf(root.ancNow)

                Repeater {
                    model: root.strengths
                    PlasmaComponents3.TabButton {
                        required property string modelData
                        text: root.strengthLabels[modelData]
                        onClicked: root.setAnc(modelData)
                    }
                }
            }
            Problem {
                section: "noise"
            }

            Section {
                text: "Find earbuds"
            }
            Row {
                visible: root.ringing || root.ringConfirm === ""
                uniformCellSizes: true

                PlasmaComponents3.Button {
                    Layout.fillWidth: true
                    visible: root.ringing
                    icon.name: "media-playback-stop-symbolic"
                    text: "Stop"
                    onClicked: root.ring(root.ringing, false)
                }
                RingButton {
                    visible: !root.ringing
                    bud: "left"
                    live: root.isLive(root.view.Left ?? -1, root.view.LeftLastSeen ?? false, root.view.LeftState ?? "")
                }
                RingButton {
                    visible: !root.ringing
                    bud: "right"
                    live: root.isLive(root.view.Right ?? -1, root.view.RightLastSeen ?? false, root.view.RightState ?? "")
                }
            }
            Kirigami.InlineMessage {
                Layout.fillWidth: true
                visible: root.ringConfirm !== "" && !root.ringing
                type: Kirigami.MessageType.Warning
                text: "Plays a loud sound. Take it out of your ear first."
                actions: [
                    Kirigami.Action {
                        text: `Ring ${root.ringConfirm}`
                        onTriggered: root.ring(root.ringConfirm, true)
                    },
                    Kirigami.Action {
                        text: "Cancel"
                        onTriggered: root.ringConfirm = ""
                    }
                ]
            }
            Problem {
                section: "find"
            }
        }
    }

    Component {
        id: devicesPage

        ColumnLayout {
            spacing: Kirigami.Units.smallSpacing

            SwitchRow {
                key: "dual"
                label: "Dual connection"
            }
            Problem {
                section: "devices"
            }
            ListView {
                Layout.fillWidth: true
                visible: root.devices.length > 0
                implicitHeight: contentHeight
                interactive: false
                spacing: Kirigami.Units.smallSpacing
                highlight: PlasmaExtras.Highlight {}
                highlightMoveDuration: Kirigami.Units.shortDuration
                highlightResizeDuration: Kirigami.Units.shortDuration
                currentIndex: -1
                model: root.devices.length
                delegate: PlasmaExtras.ExpandableListItem {
                    id: device

                    required index
                    readonly property var modelData: root.devices[index] ?? ["", false, false, ""]
                    readonly property string address: modelData[3]
                    readonly property bool busy: `device:${address}` in root.pending
                    readonly property bool linked: root.effective(`device:${address}`, modelData[1])

                    icon: root.deviceIcon(modelData[0])
                    title: modelData[0]
                    subtitle: busy ? (linked ? "Connecting..." : "Disconnecting...") : modelData[2] ? "This device" : linked ? "Connected" : ""
                    isBusy: busy
                    HoverHandler {
                        id: deviceHover
                    }
                    PlasmaComponents3.ToolTip {
                        visible: deviceHover.hovered && !device.modelData[2] && !device.linked && !root.dualOn
                        text: "Turn on dual connection to connect a second device"
                    }
                    defaultActionButtonAction: modelData[2] ? null : action
                    property QQC2.Action action: QQC2.Action {
                        enabled: !device.busy && (device.linked || root.dualOn)
                        icon.name: device.linked ? "network-disconnect-symbolic" : "network-connect-symbolic"
                        text: device.linked ? "Disconnect" : "Connect"
                        onTriggered: root.setDevice(device.address, !device.linked)
                    }
                }
            }
            PlasmaExtras.PlaceholderMessage {
                Layout.fillWidth: true
                Layout.topMargin: Kirigami.Units.gridUnit
                visible: root.devices.length === 0
                text: "No devices"
            }
        }
    }

    Component {
        id: gesturesPage

        ColumnLayout {
            spacing: Kirigami.Units.smallSpacing

            Row {
                visible: root.gestures.length > 0

                Item {
                    Layout.preferredWidth: Kirigami.Units.gridUnit * 4
                }
                Repeater {
                    model: root.gestureDevices
                    PlasmaComponents3.Label {
                        required property int modelData
                        Layout.fillWidth: true
                        Layout.preferredWidth: 1
                        horizontalAlignment: Text.AlignHCenter
                        font.bold: true
                        text: root.deviceName(modelData)
                    }
                }
            }
            Repeater {
                model: root.gestureKinds
                Row {
                    id: kindRow
                    required property int modelData

                    PlasmaComponents3.Label {
                        Layout.preferredWidth: Kirigami.Units.gridUnit * 4
                        wrapMode: Text.Wrap
                        text: root.gestures.find(g => g[2] === kindRow.modelData)[4]
                    }
                    Repeater {
                        model: root.gestureDevices
                        GestureCell {
                            required property int modelData
                            device: modelData
                            kind: kindRow.modelData
                        }
                    }
                }
            }
            PlasmaExtras.PlaceholderMessage {
                Layout.fillWidth: true
                Layout.topMargin: Kirigami.Units.gridUnit
                visible: root.gestures.length === 0
                text: "No gestures"
            }
            Problem {
                section: "gestures"
            }
        }
    }

    Component {
        id: settingsPage

        ColumnLayout {
            spacing: Kirigami.Units.smallSpacing

            Section {
                visible: root.presets.length > 0
                text: "Equalizer"
            }
            Row {
                visible: root.presets.length > 0

                PlasmaComponents3.ComboBox {
                    Layout.fillWidth: true
                    model: root.presets
                    currentIndex: root.presets.indexOf(root.effective("eq", root.view.EqPreset ?? ""))
                    enabled: !("eq" in root.pending)
                    onActivated: index => root.setPreset(root.presets[index])
                }
                Busy {
                    running: "eq" in root.pending
                }
            }
            Repeater {
                model: root.showBands ? root.customEq.length : 0
                BandRow {}
            }
            UltraRow {}

            Section {
                text: "Options"
            }
            SwitchRow {
                key: "ldac"
                label: "LDAC"
            }
            SwitchRow {
                key: "spatial"
                label: "Spatial audio"
            }
            SwitchRow {
                key: "low_latency"
                label: "Low latency"
            }
            SwitchRow {
                key: "in_ear"
                label: "In-ear detection"
            }
            Problem {
                section: "settings"
            }

            Row {
                PlasmaComponents3.Label {
                    Layout.fillWidth: true
                    text: "Ear tip fit"
                }
                Busy {
                    running: root.fitBusy
                }
                PlasmaComponents3.Button {
                    text: root.fitBusy ? "Checking..." : "Check"
                    enabled: !root.fitBusy
                    onClicked: root.testFit()
                }
            }
            Repeater {
                model: root.fitBusy || !root.view.Fit || !root.plasmoidItem.fitShown ? [] : ["Left", "Right"]
                FitRow {
                    required property string modelData
                    required property int index
                    name: modelData
                    result: root.view.Fit.split(",")[index]
                }
            }
            Problem {
                section: "fit"
            }
            GridLayout {
                Layout.fillWidth: true
                Layout.topMargin: Kirigami.Units.largeSpacing
                columns: 2
                columnSpacing: Kirigami.Units.largeSpacing
                rowSpacing: 0

                Repeater {
                    model: root.info.length * 2
                    delegate: Kirigami.SelectableLabel {
                        required property int index
                        readonly property var row: root.info[Math.floor(index / 2)]

                        Layout.fillWidth: index % 2 === 1
                        horizontalAlignment: index % 2 ? Text.AlignRight : Text.AlignLeft
                        color: Kirigami.Theme.disabledTextColor
                        font: Kirigami.Theme.smallFont
                        text: row?.[index % 2] ?? ""
                    }
                }
            }
        }
    }

    PlasmaComponents3.ScrollView {
        id: scroll
        anchors.fill: parent
        PlasmaComponents3.ScrollBar.horizontal.policy: PlasmaComponents3.ScrollBar.AlwaysOff
        PlasmaComponents3.ScrollBar.vertical.policy: PlasmaComponents3.ScrollBar.AsNeeded
        contentWidth: availableWidth
        contentHeight: content.implicitHeight + root.margin * 2

        ColumnLayout {
            id: content
            x: root.margin
            y: root.margin
            width: scroll.availableWidth - root.margin * 2
            spacing: Kirigami.Units.smallSpacing

            PlasmaExtras.PlaceholderMessage {
                Layout.fillWidth: true
                Layout.preferredHeight: Kirigami.Units.gridUnit * 12
                visible: !root.showLayout
                iconName: "audio-headphones-symbolic"
                text: root.plasmoidItem.running ? "Not connected" : "Service not running"
                explanation: root.plasmoidItem.running ? "Take them out of the case." : "Start buds-tray."
            }
            BatteryRow {
                visible: !root.showLayout && root.plasmoidItem.running && root.hasLevels
                opacity: 0.6
            }

            RowLayout {
                Layout.alignment: Qt.AlignHCenter
                visible: root.reconnecting
                spacing: Kirigami.Units.smallSpacing

                Busy {
                    running: parent.visible
                }
                PlasmaComponents3.Label {
                    text: "Reconnecting..."
                }
            }

            Loader {
                Layout.fillWidth: true
                visible: root.showLayout
                enabled: !root.showHeld
                opacity: root.showHeld ? 0.5 : 1
                active: root.showLayout
                sourceComponent: [mainPage, devicesPage, settingsPage, gesturesPage][root.tab]
            }
        }
    }
}
