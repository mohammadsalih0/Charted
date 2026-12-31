import QtQuick
import QtQuick.Window
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Dialogs

ApplicationWindow {
    id: win
    width: 1100; height: 720; minimumWidth: 760; minimumHeight: 480
    visible: true
    title: "Charted"
    flags: Qt.Window | Qt.FramelessWindowHint

    SystemPalette { id: system }
    readonly property bool dark: system.window.hslLightness < 0.5
    readonly property color ink: dark ? "#F2F4F7" : "#12161C"
    readonly property color dim: dark ? "#9BA1AB" : "#545B66"
    readonly property color soft: dark ? "#14161A" : "#F7F7F8"
    color: dark ? "black" : "white"

    property var scans: []
    property var words: []
    property string current: ""
    property string body: ""
    property string picture: ""
    property string note: ""
    property bool busy: false
    property bool trashView: false
    property bool fixing: false
    property int shot: 0

    function refresh() { cli.run("list", ["list", "--json"].concat(trashView ? ["--trash"] : [], ["--", search.text])) }
    function select(id) {
        current = id; body = ""; picture = ""; words = []; fixing = false
        if (!id) return
        const file = cli.temp("page" + (++shot))
        cli.run("text:" + id, ["text", id])
        cli.run("image:" + id + ":" + file, ["image", id, file])
    }
    function scan(urls) {
        const files = urls.map(u => cli.local(u)).filter(f => f)
        if (busy || !files.length) return
        busy = true; note = "Reading…"
        cli.run("scan", ["scan", "--lang", lang.currentIndex ? lang.currentText : "auto", "--"].concat(files))
    }

    Connections {
        target: cli
        function onDone(tag, ok, out, err) {
            const part = tag.split(":")
            if (tag === "scan") {
                win.busy = false
                win.note = ok ? "" : err.trim().split("\n").slice(-2).join(" ")
                const last = out.trim().split("\n").pop().split("\t")[0]
                win.trashView = false; win.refresh()
                if (last) win.select(last)
            } else if (!ok) win.note = err.trim()
            else if (part[0] === "list") win.scans = JSON.parse(out)
            else if (part[0] === "languages") lang.model = ["Detect language"].concat(JSON.parse(out))
            else if (part[0] === "text") { if (part[1] === win.current) win.body = out }
            else if (part[0] === "image") { if (part[1] === win.current) win.picture = cli.url(part.slice(2).join(":")) }
            else if (part[0] === "words") { if (part[1] === win.current) win.words = JSON.parse(out) }
            else if (tag === "fix") { cli.run("words:" + win.current, ["words", win.current]); cli.run("text:" + win.current, ["text", win.current]) }
            else if (tag === "moved") { win.select(""); win.refresh() }
            else if (tag === "export") win.note = "PDF saved"
        }
    }
    Component.onCompleted: { cli.run("languages", ["languages", "--json"]); refresh() }

    component Pill: Button {
        id: pill
        property color fill: "transparent"
        property color fg: win.ink
        implicitHeight: 40; leftPadding: 18; rightPadding: 18
        opacity: enabled ? 1 : 0.4
        background: Rectangle { radius: height / 2; color: pill.fill; border.width: pill.visualFocus ? 2 : 0; border.color: win.ink }
        contentItem: Text { text: pill.text; color: pill.fg; font.pixelSize: 15; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
    }

    header: Item {
        implicitHeight: 52
        DragHandler { target: null; onActiveChanged: if (active) win.startSystemMove() }
        TapHandler { onDoubleTapped: win.visibility === Window.Maximized ? win.showNormal() : win.showMaximized() }
        RowLayout {
            anchors.fill: parent; anchors.leftMargin: 24; anchors.rightMargin: 16; spacing: 10
            // The mark: a page under a scan line.
            Item {
                implicitWidth: 24; implicitHeight: 26
                Rectangle { x: 4; width: 16; height: 26; radius: 3; color: "#FFD6C2" }
                Rectangle { y: 11; width: 24; height: 4; radius: 2; color: "#4FBFA6" }
            }
            Text { text: "Charted"; color: win.ink; font.family: "serif"; font.pixelSize: 20 }
            Item { Layout.fillWidth: true }
            Text { text: win.note; color: win.dim; elide: Text.ElideRight; Layout.maximumWidth: 420; font.pixelSize: 13 }
            ComboBox { id: lang; model: ["Detect language"]; implicitWidth: 170; Accessible.name: "Language of new scans" }
            Repeater {
                model: [["–", "#D3F1E5", "Minimize"], ["□", "#E6E0FF", "Maximize"], ["×", "#FFD6C2", "Close"]]
                Pill {
                    implicitWidth: 32; implicitHeight: 32; leftPadding: 0; rightPadding: 0
                    text: modelData[0]; fill: modelData[1]; fg: "#12161C"
                    Accessible.name: modelData[2]
                    onClicked: index === 0 ? win.showMinimized() : index === 2 ? win.close()
                        : win.visibility === Window.Maximized ? win.showNormal() : win.showMaximized()
                }
            }
        }
    }

    RowLayout {
        anchors.fill: parent; anchors.margins: 24; spacing: 32
        ColumnLayout {
            Layout.preferredWidth: 260; Layout.maximumWidth: 260; spacing: 10
            ListView {
                Layout.fillWidth: true; Layout.fillHeight: true; clip: true; spacing: 4
                model: win.scans
                delegate: ItemDelegate {
                    id: row
                    width: ListView.view.width
                    onClicked: win.select(modelData.id)
                    background: Rectangle { radius: 14; color: modelData.id === win.current || row.hovered ? win.soft : "transparent" }
                    contentItem: Column {
                        spacing: 4
                        Text { width: parent.width; text: modelData.name; textFormat: Text.PlainText; color: win.ink; elide: Text.ElideRight; font.pixelSize: 15 }
                        Text { text: new Date(modelData.created * 1000).toLocaleDateString(); color: win.dim; font.pixelSize: 13 }
                    }
                }
            }
            TextField {
                id: search
                Layout.fillWidth: true; placeholderText: "Search"; color: win.ink; placeholderTextColor: win.dim
                leftPadding: 16; implicitHeight: 40; enabled: !win.trashView
                background: Rectangle { radius: 20; color: win.soft }
                onTextChanged: win.refresh()
            }
            Pill { Layout.fillWidth: true; text: "Import"; fill: "#D3F1E5"; fg: "#0F4434"; enabled: !win.busy; onClicked: opener.open() }
            Pill { Layout.fillWidth: true; text: win.trashView ? "Back to scans" : "Trash"
                onClicked: { win.trashView = !win.trashView; win.select(""); win.refresh() } }
        }

        Rectangle {
            visible: !win.current
            Layout.fillWidth: true; Layout.fillHeight: true; radius: 24; color: win.soft
            Column {
                anchors.centerIn: parent; spacing: 12
                Text { anchors.horizontalCenter: parent.horizontalCenter; text: win.trashView ? "Trash" : "Drop a picture here"; color: win.ink; font.pixelSize: 20 }
                Text { anchors.horizontalCenter: parent.horizontalCenter; text: "PNG or JPEG. It stays on this computer."; color: win.dim; visible: !win.trashView }
                Pill { anchors.horizontalCenter: parent.horizontalCenter; text: win.trashView ? "Empty trash" : "Choose a file"
                    fill: "#D3F1E5"; fg: "#0F4434"; enabled: !win.busy
                    onClicked: win.trashView ? confirm.open() : opener.open() }
            }
        }

        ColumnLayout {
            visible: !!win.current
            spacing: 16
            RowLayout {
                Layout.fillHeight: true; spacing: 24
                Rectangle {
                    Layout.preferredWidth: (win.width - 340) * 0.42; Layout.fillHeight: true; radius: 12; color: win.soft
                    Image { anchors.fill: parent; anchors.margins: 8; source: win.picture; fillMode: Image.PreserveAspectFit; autoTransform: true; asynchronous: true; sourceSize.width: 1600 }
                }
                ScrollView {
                    id: pane
                    Layout.fillWidth: true; Layout.fillHeight: true; contentWidth: availableWidth; clip: true
                    Column {
                        width: pane.availableWidth
                        TextEdit {
                            id: reader
                            visible: !win.fixing; width: parent.width; text: win.body; textFormat: TextEdit.PlainText
                            readOnly: true; selectByMouse: true; wrapMode: TextEdit.Wrap; color: win.ink; font.pixelSize: 17
                        }
                        Flow {
                            visible: win.fixing; width: parent.width; spacing: 4
                            layoutDirection: win.words.length && win.words[0].rtl ? Qt.RightToLeft : Qt.LeftToRight
                            Repeater {
                                model: win.words
                                Pill {
                                    implicitHeight: 32; leftPadding: 6; rightPadding: 6; text: modelData.text
                                    fill: modelData.unsure ? "#FFEDB0" : "transparent"; fg: modelData.unsure ? "#3D2E00" : win.ink
                                    onClicked: { editor.at = modelData.at; field.text = modelData.text; editor.open() }
                                }
                            }
                        }
                    }
                }
            }
            RowLayout {
                spacing: 12
                Item { Layout.fillWidth: true }
                Pill { text: win.trashView ? "Restore" : "Move to trash"; onClicked: cli.run("moved", [win.trashView ? "restore" : "trash", win.current]) }
                Pill { text: "Copy"; fill: "#D3F1E5"; fg: "#0F4434"; enabled: !!win.body
                    onClicked: { reader.selectAll(); reader.copy(); reader.deselect(); win.note = "Copied" } }
                Pill { text: win.fixing ? "Done" : "Fix words"; fill: "#E6E0FF"; fg: "#2D2168"; visible: !win.trashView
                    onClicked: { win.fixing = !win.fixing; if (win.fixing) cli.run("words:" + win.current, ["words", win.current]) } }
                Pill { text: "Export PDF"; fill: "#FFD6C2"; fg: "#5A230D"; onClicked: saver.open() }
            }
        }
    }

    DropArea { anchors.fill: parent; onDropped: drop => { if (drop.hasUrls) win.scan(Array.from(drop.urls)) } }
    FileDialog { id: opener; fileMode: FileDialog.OpenFiles; nameFilters: ["Pictures (*.png *.jpg *.jpeg *.PNG *.JPG *.JPEG)"]; onAccepted: win.scan(Array.from(selectedFiles)) }
    FileDialog { id: saver; fileMode: FileDialog.SaveFile; defaultSuffix: "pdf"; nameFilters: ["PDF (*.pdf)"]; onAccepted: cli.run("export", ["export", "--", win.current, cli.local(selectedFile)]) }
    Dialog {
        id: editor
        property var at: []
        anchors.centerIn: parent; modal: true; title: "Fix word"; standardButtons: Dialog.Save | Dialog.Cancel
        TextField { id: field; implicitWidth: 260; onAccepted: editor.accept() }
        onAccepted: cli.run("fix", ["fix", "--", win.current].concat(at.map(String), [field.text]))
    }
    Dialog {
        id: confirm
        anchors.centerIn: parent; modal: true; title: "Delete everything in the trash?"; standardButtons: Dialog.Yes | Dialog.No
        onAccepted: cli.run("moved", ["empty-trash"])
    }

    // With no system frame, the edges have to resize the window themselves.
    Repeater {
        model: [Qt.LeftEdge, Qt.RightEdge, Qt.TopEdge, Qt.BottomEdge, Qt.LeftEdge | Qt.TopEdge,
                Qt.RightEdge | Qt.TopEdge, Qt.LeftEdge | Qt.BottomEdge, Qt.RightEdge | Qt.BottomEdge]
        MouseArea {
            parent: Overlay.overlay
            readonly property bool l: modelData & Qt.LeftEdge
            readonly property bool r: modelData & Qt.RightEdge
            readonly property bool t: modelData & Qt.TopEdge
            readonly property bool b: modelData & Qt.BottomEdge
            readonly property bool corner: (l || r) && (t || b)
            visible: win.visibility !== Window.Maximized
            width: corner ? 12 : (l || r) ? 6 : parent.width - 24
            height: corner ? 12 : (t || b) ? 6 : parent.height - 24
            x: l ? 0 : r ? parent.width - width : 12
            y: t ? 0 : b ? parent.height - height : 12
            cursorShape: corner ? ((l && t) || (r && b) ? Qt.SizeFDiagCursor : Qt.SizeBDiagCursor) : (l || r) ? Qt.SizeHorCursor : Qt.SizeVerCursor
            onPressed: win.startSystemResize(modelData)
        }
    }
}
