//! Port of `Stripe\RelatedObject` and `Stripe\RelatedSingletonObject`: the
//! reference an event notification carries to the API resource it is about.

use crate::value::Value;

/// Reference to the API resource relevant to an event.
#[derive(Clone, Debug, PartialEq)]
pub struct RelatedObject {
    /// Unique identifier of the related object.
    pub id: Value,
    /// The "object" of the related object.
    pub type_: Value,
    /// A relative url to retrieve the related object.
    pub url: Value,
}

impl RelatedObject {
    pub fn new(json: &Value) -> Self {
        RelatedObject { id: json["id"].clone(), type_: json["type"].clone(), url: json["url"].clone() }
    }
}

/// Reference to a singleton API resource (one without an id, such as the
/// balance) relevant to an event.
#[derive(Clone, Debug, PartialEq)]
pub struct RelatedSingletonObject {
    /// The "object" of the related object.
    pub type_: Value,
    /// A relative url to retrieve the related object.
    pub url: Value,
}

impl RelatedSingletonObject {
    pub fn new(json: &Value) -> Self {
        RelatedSingletonObject { type_: json["type"].clone(), url: json["url"].clone() }
    }
}

/// `EventNotification::RELATED_OBJECT_CLASS`: the class used to deserialize
/// the `related_object` payload of a notification class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelatedObjectClass {
    /// [`RelatedObject`] (the default).
    RelatedObject,
    /// [`RelatedSingletonObject`].
    RelatedSingletonObject,
}

/// A deserialized `related_object`: an instance of the notification class's
/// [`RelatedObjectClass`].
#[derive(Clone, Debug, PartialEq)]
pub enum AnyRelatedObject {
    Object(RelatedObject),
    Singleton(RelatedSingletonObject),
}

impl AnyRelatedObject {
    /// `new $relatedObjectClass($json)`.
    pub fn new(class: RelatedObjectClass, json: &Value) -> Self {
        match class {
            RelatedObjectClass::RelatedObject => AnyRelatedObject::Object(RelatedObject::new(json)),
            RelatedObjectClass::RelatedSingletonObject => AnyRelatedObject::Singleton(RelatedSingletonObject::new(json)),
        }
    }

    /// The "object" of the related object.
    pub fn type_(&self) -> &Value {
        match self {
            AnyRelatedObject::Object(o) => &o.type_,
            AnyRelatedObject::Singleton(o) => &o.type_,
        }
    }

    /// A relative url to retrieve the related object.
    pub fn url(&self) -> &Value {
        match self {
            AnyRelatedObject::Object(o) => &o.url,
            AnyRelatedObject::Singleton(o) => &o.url,
        }
    }

    pub fn as_object(&self) -> Option<&RelatedObject> {
        match self {
            AnyRelatedObject::Object(o) => Some(o),
            AnyRelatedObject::Singleton(_) => None,
        }
    }

    pub fn as_singleton(&self) -> Option<&RelatedSingletonObject> {
        match self {
            AnyRelatedObject::Singleton(o) => Some(o),
            AnyRelatedObject::Object(_) => None,
        }
    }
}
