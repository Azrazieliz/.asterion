//! The installed native host creates and authors new packages without a custom runtime.
use asterion_store::{host, Package};
use serde_json::{json, Value};

fn request(h: u64, q: Value) -> Value {
    host::request(h, &q).unwrap()
}

fn create(path: &std::path::Path, id: &str, profile: &str) -> (u64, String) {
    let h = host::open(
        path.to_str().unwrap(),
        &json!({"edit":true,"create":{"id":id,"profile":profile}}),
    ).unwrap();
    let info = request(h, json!({"method":"inspect"}));
    for field in ["objects","resources","embedded","dependencies","metadata"] {
        assert_eq!(info["manifest"][field], json!({}));
    }
    assert_eq!(info["manifest"]["entrypoints"], json!([]));
    assert_eq!(info["selected"], "");
    assert_eq!(info["manifest"]["profile"], profile);
    assert_eq!(host::frame(h, 400, 240).unwrap().len(), 400*240*4);
    (h, info["revision"].as_str().unwrap().to_owned())
}

#[test]
fn neutral_authoring_reopen_and_save_as() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.asterion");
    let (h, initial) = create(&path, "Notes", "intelligence");
    assert!(host::open(path.to_str().unwrap(), &json!({"edit":true,"create":{"id":"Other"}})).is_err());

    let first = request(h, json!({"method":"author","expected":initial,"objects":[
        {"id":"facts","type":"core:data","refs":[],"authority":"editable","value":{"count":3}},
        {"id":"page","type":"core:representation","refs":[],"authority":"editable","value":{
            "kind":"page","title":"Notebook","blocks":[
                {"kind":"paragraph","text":"Three recorded observations."},
                {"kind":"object","label":"Open data","target":"Notes/facts"}
            ]
        }}
    ]}));
    assert!(host::request(h, &json!({"method":"author","expected":initial,"objects":[
        {"id":"late","type":"core:data","refs":[],"value":0}
    ]})).is_err());
    let rev = first["revision"].as_str().unwrap();
    assert!(host::request(h, &json!({"method":"author","expected":rev,"objects":[
        {"id":"newData","type":"core:data","refs":[],"value":1},
        {"id":"facts","type":"core:data","refs":[],"value":0}
    ]})).is_err());
    assert_eq!(request(h,json!({"method":"inspect"}))["revision"], rev);

    request(h,json!({"method":"select","id":"page"}));
    assert_eq!(host::frame(h,640,420).unwrap().len(),640*420*4);

    let compiled = request(h,json!({"method":"compileAdd","expected":rev,
        "source":"asterion 2; package Notes intelligence; export fn twice(x:int) -> int = x * 2;"}));
    let compiled_rev = compiled["revision"].as_str().unwrap();
    let more = request(h,json!({"method":"compileAdd","expected":compiled_rev,
        "source":"asterion 2; package Notes intelligence; export fn plus(x:int) -> int = call(Notes/twice,x=x) + 1;"}));
    let current = more["revision"].as_str().unwrap();
    assert_eq!(request(h,json!({"method":"run","entry":"Notes/plus","inputs":{"x":7}}))["result"],15);
    assert!(host::request(h,&json!({"method":"compileAdd","expected":current,
        "source":"asterion 2; package Notes intelligence; export fn broken(x:int) -> bool = x + 1;"})).is_err());
    assert!(host::request(h,&json!({"method":"compileAdd","expected":current,
        "source":"asterion 2; package Notes intelligence; export fn twice(x:int) -> int = 0;"})).is_err());

    let edited = request(h,json!({"method":"edit","expected":current,"id":"facts","value":{"count":4}}));
    let edited_rev=edited["revision"].as_str().unwrap();
    let duplicate = dir.path().join("copy.asterion");
    assert_eq!(request(h,json!({"method":"saveAs","expected":edited_rev,"path":duplicate.to_str().unwrap()}))["revision"],edited_rev);
    assert!(host::request(h,&json!({"method":"saveAs","expected":edited_rev,"path":duplicate.to_str().unwrap()})).is_err());
    host::close(h);

    for file in [&path,&duplicate] {
        let opened=host::open(file.to_str().unwrap(),&json!({})).unwrap();
        assert_eq!(request(opened,json!({"method":"inspect"}))["revision"],edited_rev);
        assert_eq!(request(opened,json!({"method":"object","id":"facts"}))["value"]["count"],4);
        assert_eq!(request(opened,json!({"method":"run","entry":"Notes/plus","inputs":{"x":8}}))["result"],17);
        assert_eq!(request(opened,json!({"method":"verify"}))["verified"],true);
        assert!(host::request(opened,&json!({"method":"author","expected":edited_rev,"objects":[
            {"id":"blocked","type":"core:data","refs":[],"value":0}
        ]})).is_err());
        host::close(opened);
    }
    let copy=Package::open(&duplicate).unwrap();
    assert_eq!(copy.manifest(&initial).unwrap()["objects"],json!({}));
}

#[test]
fn blank_package_profiles_share_the_same_native_host() {
    let dir=tempfile::tempdir().unwrap();
    for (ext,profile) in [("asterion","intelligence"),("astk","knowledge"),("asta","asset"),("astmodel","model")] {
        let path=dir.path().join(format!("blank.{ext}"));
        let (h,rev)=create(&path,"Blank",profile);
        host::close(h);
        let reopened=host::open(path.to_str().unwrap(),&json!({})).unwrap();
        assert_eq!(request(reopened,json!({"method":"inspect"}))["revision"],rev);
        host::close(reopened);
    }
}
