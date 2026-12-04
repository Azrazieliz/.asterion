//! Direct reading-surface prose editing and recoverable contextual revisions.
use asterion_store::host;
use serde_json::{json,Value};
fn ask(h:u64,q:Value)->Value{host::request(h,&q).unwrap_or_else(|e|panic!("{q}: {e}"))}
fn rev(v:&Value)->&str{v["revision"].as_str().unwrap()}
#[test]
fn edit_publication_without_object_navigation_and_undo_redo(){
    let dir=tempfile::tempdir().unwrap();let path=dir.path().join("notes.asterion");
    let h=host::open(path.to_str().unwrap(),&json!({"edit":true,"create":{"id":"Notes"}})).unwrap();
    let start=ask(h,json!({"method":"inspect"}));
    let state=ask(h,json!({"method":"author","expected":rev(&start),"home":"publication","objects":[
        {"id":"publication","type":"core:representation","refs":[],"authority":"editable","value":{"kind":"publication","title":"Old study","blocks":[{"kind":"paragraph","text":"Old observation"},{"kind":"caption","text":"Old source"}]}},
        {"id":"fixed","type":"core:representation","refs":[],"authority":"fixed","value":{"kind":"publication","title":"Old authority","blocks":[]}},
        {"id":"unrelated","type":"core:data","refs":[],"value":"Old source"}
    ]}));
    host::frame(h,800,900).unwrap();
    let tree=ask(h,json!({"method":"accessibilityTree"}));
    let index=tree["nodes"].as_array().unwrap().iter().position(|n|n["label"]=="Old observation"&&n["actionable"]==true).expect("direct text selection");
    let selected=ask(h,json!({"method":"accessibilityAction","frame":tree["frame"],"index":index}));
    assert_eq!(selected["context"]["value"],"Old observation");
    let preview=ask(h,json!({"method":"contextPreview","expected":rev(&state),"value":"Old revised observation"}));
    assert_eq!(preview["committed"],false);
    let edited=ask(h,json!({"method":"contextModify","expected":rev(&state),"value":"Old revised observation","preview":preview["preview"]}));
    let replaced=ask(h,json!({"method":"contextCommand","expected":rev(&edited),"text":"replace \"Old\" with \"New\""}));
    assert_eq!(replaced["occurrences"],3);assert_eq!(replaced["protectedMatches"],1);
    let final_pin=rev(&replaced["modification"]);
    let object=ask(h,json!({"method":"object","id":"publication"}));
    assert_eq!(object["value"]["title"],"New study");
    assert_eq!(object["value"]["blocks"][0]["text"],"New revised observation");
    assert_eq!(ask(h,json!({"method":"object","id":"unrelated"}))["value"],"Old source");
    assert_eq!(ask(h,json!({"method":"object","id":"fixed"}))["value"]["title"],"Old authority");
    let undo=ask(h,json!({"method":"readerUndo","expected":final_pin}));
    assert_eq!(rev(&undo),rev(&edited));
    assert_eq!(ask(h,json!({"method":"readerUndo","expected":rev(&undo)}))["revision"],rev(&state));
    let redo=ask(h,json!({"method":"readerRedo","expected":rev(&state)}));
    assert_eq!(rev(&redo),rev(&edited));
    assert_eq!(ask(h,json!({"method":"readerRedo","expected":rev(&redo)}))["revision"],final_pin);
    assert!(host::request(h,&json!({"method":"contextSelect","part":"/refs","expected":final_pin})).is_err());
    host::close(h);
    let h=host::open(path.to_str().unwrap(),&json!({})).unwrap();
    assert!(host::request(h,&json!({"method":"contextSelect","part":"/value/title","expected":final_pin})).is_err());
    host::close(h);
}
