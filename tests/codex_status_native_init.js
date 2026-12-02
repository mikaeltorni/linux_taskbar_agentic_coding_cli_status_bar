// Exercise actual GObject initialization without starting a desktop session.
const Gio = imports.gi.Gio;
const GObject = imports.gi.GObject;
const [, bytes] = Gio.File.new_for_path(`${ARGV[0]}/agentic-cli-status@local/extension.js`).load_contents(null);
// GObject.Object has no Clutter `event` vfunc outside the Shell process, so
// the native registration check strips vfunc_event (covered separately by the
// pure routing helpers and the source assertions in tests/gjs.rs).
const source = new TextDecoder().decode(bytes).replace(/^import .*;$/gm, '')
    .replace('export default class', 'class')
    .replace(/  vfunc_event\(event\) \{\n(?:[^\n]*\n)*?  \}\n/, '');
class Actor {
    /** Create an isolated actor.
     * Parameters: self - actor instance; options - actor properties.
     * Returns: None.
     */
    constructor(options = {}) {
        print(`self=${this}, options=${JSON.stringify(options)}`);
        Object.assign(this, options);
        this.children = [];
        print(null);
    }
    add_child = actor => this.children.push(actor);
}
const Parent = GObject.registerClass(class CodexStatusNativeParent extends GObject.Object {
    /** Initialize the native button parent.
     * Parameters: self - button instance; alignment - menu alignment; name - button name.
     * Returns: None.
     */
    _init(alignment, name) {
        print(`self=${this}, alignment=${alignment}, name=${name}`);
        super._init();
        print(null);
    }
    /** Attach an actor to the native button.
     * Parameters: self - button instance; actor - child actor.
     * Returns: None.
     */
    add_child(actor) {
        print(`self=${this}, actor=${actor}`);
        this.child = actor;
        print(null);
    }
});
const Button = new Function('GObject', 'PanelMenu', 'Extension', 'St', 'Clutter',
    `${source}\nreturn AgenticCliStatusButton;`)(GObject, {Button: Parent}, class {},
    {BoxLayout: Actor, Label: Actor}, {ActorAlign: {CENTER: 0}});
const button = new Button();
if (!(button._codexTracking instanceof Map) || button._segments.size !== 7 || !button._segments.has('vibe'))
    throw Error('Codex tracking and all status labels must initialize on a native button');
print('PASS: Codex status button initializes on a real GObject parent.');
