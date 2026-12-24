use super::*;

const TYPES: &str =
    include_str!("../../../android/app/src/main/kotlin/com/yrfns/farhand/core/Types.kt");

/// The names in `enum class <name> { … }`, in order.
fn in_kotlin(name: &str) -> Vec<&'static str> {
    let start = format!("enum class {name} {{");
    let (_, rest) = TYPES.split_once(&start).unwrap();
    let (names, _) = rest.split_once('}').unwrap();
    names
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect()
}

fn same<T: Mirror + PartialEq + std::fmt::Debug>() {
    let name = T::CLASS.rsplit(['.', '$']).next().unwrap();
    assert_eq!(in_kotlin(name), T::NAMES, "{name}");
    for (place, value) in T::ALL.iter().enumerate() {
        assert_eq!(value.place(), place, "{value:?}");
        assert_eq!(format!("{value:?}"), T::NAMES[place]);
        assert_eq!(
            from_place::<T>(i32::try_from(place).unwrap()).unwrap(),
            *value
        );
    }
    assert!(from_place::<T>(-1).is_err());
    assert!(from_place::<T>(i32::try_from(T::ALL.len()).unwrap()).is_err());
}

#[test]
fn both_sides_have_the_same_enums() {
    same::<Platform>();
    same::<Codec>();
    same::<RelayKind>();
    same::<Role>();
    same::<Direction>();
    same::<TransferPhase>();
    same::<EndReason>();
    same::<PointerButton>();
    same::<PointerLook>();
    same::<TouchPhase>();
    same::<SystemKey>();
    same::<PowerAct>();
    same::<BackendKind>();
    // None was forgotten here.
    assert_eq!(TYPES.matches("enum class ").count(), 13);
}
