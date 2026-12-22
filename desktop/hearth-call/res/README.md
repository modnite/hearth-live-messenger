`person.bin` finds the person in a camera picture, for blurring or removing the background in calls.

It is Google's MediaPipe selfie segmentation model (landscape), Copyright Google LLC, used under the
Apache License 2.0 (https://www.apache.org/licenses/LICENSE-2.0). Changed by Hearth: the same numbers,
repacked by `desktop/tools/pack_person_model.py` into a file `src/person.rs` can read.
Model card: https://developers.google.com/static/ml-kit/images/vision/selfie-segmentation/selfie-model-card.pdf
