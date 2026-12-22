//! Pattern: Decorator (test) – an accessor reads only what its buffer view holds.

use crate::model_check::{Fault, ModelLimits, inspect};
use crate::model_check_tests::glb;

const FRAME: &str = r#""asset":{"version":"2.0"}"#;

#[test]
fn an_accessor_must_fit_into_its_view() {
    let json = format!(
        r#"{{{FRAME},"buffers":[{{"byteLength":8}}],"bufferViews":[{{"buffer":0,"byteLength":8}}],"accessors":[{{"bufferView":0,"componentType":5126,"type":"VEC3","count":1}}]}}"#
    );
    assert_eq!(
        inspect(&glb(&json), &ModelLimits::default()),
        Err(Fault::Range)
    );
    let json = format!(
        r#"{{{FRAME},"buffers":[{{"byteLength":8}}],"bufferViews":[{{"buffer":0,"byteLength":8}}],"accessors":[{{"bufferView":0,"byteOffset":4,"componentType":5126,"type":"SCALAR","count":2}}]}}"#
    );
    assert_eq!(
        inspect(&glb(&json), &ModelLimits::default()),
        Err(Fault::Range)
    );
    let json = format!(
        r#"{{{FRAME},"buffers":[{{"byteLength":8}}],"bufferViews":[{{"buffer":0,"byteLength":8}}],"accessors":[{{"bufferView":0,"componentType":5126,"type":"SCALAR","count":2}}]}}"#
    );
    assert_eq!(inspect(&glb(&json), &ModelLimits::default()), Ok(()));
}
