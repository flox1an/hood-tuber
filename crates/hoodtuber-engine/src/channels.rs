//! Motion channels and typing mode shared between the animation engine and apps.
use serde::{de::Error as _, ser::SerializeMap, Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Map;
use std::ops::RangeInclusive;

/// What moves the hands on the keyboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TypingMode {
    #[default]
    Demo,
    Keys,
    Off,
}

/// A motion channel that runs by itself or is held by hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Yaw,
    Head,
    Nod,
    Brow,
    Eyes,
    Contact,
    Blink,
    Mouth,
    Hood,
    Arms,
}

impl Channel {
    pub const ALL: [Channel; 10] = [
        Channel::Yaw,
        Channel::Head,
        Channel::Nod,
        Channel::Brow,
        Channel::Eyes,
        Channel::Contact,
        Channel::Blink,
        Channel::Mouth,
        Channel::Hood,
        Channel::Arms,
    ];
    /// Name in the settings file and in character packages.
    pub const fn key(self) -> &'static str {
        match self {
            Channel::Yaw => "yaw",
            Channel::Head => "head",
            Channel::Nod => "nod",
            Channel::Brow => "brow",
            Channel::Eyes => "eyes",
            Channel::Contact => "contact",
            Channel::Blink => "blink",
            Channel::Mouth => "mouth",
            Channel::Hood => "hood",
            Channel::Arms => "arms",
        }
    }
    pub const fn range(self) -> RangeInclusive<i32> {
        match self {
            Channel::Contact | Channel::Blink | Channel::Mouth => 0..=100,
            _ => -100..=100,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelSetting {
    pub value: i32,
    pub auto: bool,
}

/// Stored as `"head": 0, "autohead": true` beside other settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Channels([ChannelSetting; Channel::ALL.len()]);

impl Default for Channels {
    fn default() -> Self {
        Self(
            [ChannelSetting {
                value: 0,
                auto: true,
            }; Channel::ALL.len()],
        )
    }
}
impl std::ops::Index<Channel> for Channels {
    type Output = ChannelSetting;
    fn index(&self, c: Channel) -> &ChannelSetting {
        &self.0[c as usize]
    }
}
impl std::ops::IndexMut<Channel> for Channels {
    fn index_mut(&mut self, c: Channel) -> &mut ChannelSetting {
        &mut self.0[c as usize]
    }
}
impl Serialize for Channels {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(Some(Channel::ALL.len() * 2))?;
        for c in Channel::ALL {
            map.serialize_entry(c.key(), &self[c].value)?;
            map.serialize_entry(&format!("auto{}", c.key()), &self[c].auto)?;
        }
        map.end()
    }
}
impl<'de> Deserialize<'de> for Channels {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let map = Map::deserialize(d)?;
        let mut channels = Self::default();
        for c in Channel::ALL {
            if let Some(v) = map.get(c.key()) {
                channels[c].value = i32::deserialize(v).map_err(D::Error::custom)?;
            }
            if let Some(v) = map.get(&format!("auto{}", c.key())) {
                channels[c].auto = bool::deserialize(v).map_err(D::Error::custom)?;
            }
        }
        Ok(channels)
    }
}
