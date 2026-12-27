/**
 * @file    protocol.h
 * @brief   The messages between the flight computer and the outside world.
 *
 * Frame: 0xAA 0x55, id, payload, CRC-16/CCITT-FALSE of everything before it.
 * Numbers are little-endian. The same bytes go over a pipe on a PC and over
 * the serial port on the board. The device files in `flight/octant/` tell Octant how to read
 * what the flight computer sends; the tables are in flight/README.md.
 *
 * Copyright (c) 2026 Arturo de los Rios.
 * Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
 */
#ifndef PROTOCOL_H
#define PROTOCOL_H

#include <stdint.h>

#define FRAME_MAX           160U
#define FRAME_OVERHEAD      5U

#define MSG_SENSE           0x10U   /* to the computer, 50 Hz: inertial unit and satellite navigation */
#define MSG_ENGINES_IN      0x11U   /* to the rocket, 25 Hz: engines and tanks                        */
#define MSG_ACTUATORS_IN    0x12U   /* to the spaceplane, 25 Hz: measured angles, air and heat        */
#define MSG_ROCKET          0x20U   /* from the rocket, 50 Hz: phase, attitude, commands              */
#define MSG_NAV             0x21U   /* from either, 10 Hz: where it is                                */
#define MSG_ENGINE          0x22U   /* from the rocket, 10 Hz: combustion                             */
#define MSG_HEALTH          0x23U   /* from either, 5 Hz: faults and timing                           */
#define MSG_CRAFT           0x30U   /* from the spaceplane, 50 Hz: phase, attitude, commands          */
#define MSG_ACTUATOR        0x31U   /* from the spaceplane, 25 Hz: measured angles                    */

#define MSG_ENTRY           0x32U   /* from the spaceplane, 10 Hz: the way home                       */

#define SURFACES            7U      /* elevon L R, upper flap L R, lower flap L R, rudder             */

#define SENSE_GNSS          0x0001U /* a new position and velocity is in this message                 */
#define SENSE_LAUNCH        0x0002U /* the range has given the go                                     */
#define SENSE_ATTACHED      0x0004U /* the spaceplane's separation switches are closed                */

#define SENSE_STARS         0x0008U /* the star tracker sees the stars                                */

#define DO_SRB_IGNITE       0x0001U
#define DO_RELEASE          0x0002U
#define DO_SRB_SEPARATE     0x0004U
#define DO_FAIRING_SEPARATE 0x0008U
#define DO_STAGE_SEPARATE   0x0010U
#define DO_CRAFT_SEPARATE   0x0020U

#define DO_BURN             0x01U   /* the spaceplane: the module's engines    */
#define DO_MODULE_SEPARATE  0x02U
#define DO_WHEEL_BRAKE      0x04U

typedef struct
{
    uint32_t t_ms;
    float    dv[3];         /* m/s gained in body axes since the last message, gravity not felt */
    float    turn[3];       /* rad turned about the body axes since the last message            */
    int32_t  position[3];   /* cm, Earth-fixed                                                  */
    float    velocity[3];   /* m/s, Earth-fixed                                                 */
    uint16_t flags;
    float    stars[4];      /* attitude (w, x, y, z), body to inertial                          */
} Sense;

typedef struct { float pressure, temperature, flow, mixture; } EngineReading;  /* bar, K, kg/s, ratio */

typedef struct
{
    EngineReading main[2];
    EngineReading upper[2];
    float         srb_pressure[4];
    float         srb_temperature[4];
    float         core_propellant;      /* kg */
    float         upper_propellant;     /* kg */
} EnginesIn;

typedef struct
{
    float   surface[SURFACES], wing[2], array[2], gear;         /* deg, measured */
    float   height;                     /* m over the ground, by radar   */
    float   pressure, attack, slip;     /* the air: Pa, deg, deg         */
    float   heat[3];                    /* K: nose, wing edge, belly     */
    uint8_t landed;                     /* weight on the wheels          */
} ActuatorsIn;

typedef struct
{
    float    main_throttle[2], upper_throttle[2];               /* percent */
    float    main_pitch[2], main_yaw[2], upper_pitch[2], upper_yaw[2]; /* deg */
    uint8_t  jets;                      /* coast thrusters: roll + -, pitch + -, yaw + - */
    uint16_t discretes;
} RocketCommand;

typedef struct
{
    float    surface[SURFACES], wing, array, gear;              /* deg */
    uint32_t thrusters;                 /* one bit per port */
    uint8_t  discretes;
} CraftCommand;

typedef struct
{
    uint32_t t_ms;
    double   latitude, longitude;       /* deg */
    float    altitude, downrange;       /* m, km */
    float    speed_inertial, speed_ground, climb;               /* m/s */
    float    roll, pitch, heading;      /* deg, to the local horizon */
    float    apogee, perigee, inclination;                      /* km, km, deg */
    float    load;                      /* g */
    float    dynamic_pressure;          /* kPa, estimated */
} NavReport;

typedef struct
{
    float mach;
    float attack_wanted, attack, bank_wanted, bank;             /* deg */
    float range, aside;                 /* km, m */
    float pressure, height;             /* kPa, m by radar */
    float heat[3];                      /* K */
    float speed_brake;                  /* percent */
} EntryReport;

typedef struct { uint8_t bytes[FRAME_MAX]; uint32_t length; } Frame;

typedef struct { uint8_t bytes[FRAME_MAX]; uint32_t length; uint32_t bad; } Receiver;

uint16_t Crc16(const uint8_t *data, uint32_t length);

/** Takes one byte. Returns the id of a message that is now whole and valid in `rx->bytes`, or 0. */
uint8_t Receiver_Push(Receiver *rx, uint8_t byte);
void Decode_Sense(const uint8_t *frame, Sense *out);
void Decode_Engines(const uint8_t *frame, EnginesIn *out);
void Decode_Actuators(const uint8_t *frame, ActuatorsIn *out);

void Encode_Rocket(Frame *f, uint32_t t_ms, uint8_t phase, const float q[4], const RocketCommand *c);
void Encode_Craft(Frame *f, uint32_t t_ms, uint8_t phase, const float q[4], const CraftCommand *c);
void Encode_Nav(Frame *f, const NavReport *n);
void Encode_Engine(Frame *f, uint32_t t_ms, const EnginesIn *p, const float main_thrust[2], const float srb_thrust[4],
                   const float upper_thrust[2], float core_percent, float upper_percent);
void Encode_Actuator(Frame *f, uint32_t t_ms, const ActuatorsIn *a);
void Encode_Entry(Frame *f, uint32_t t_ms, const EntryReport *e);
void Encode_Health(Frame *f, uint32_t t_ms, uint16_t faults, float time_to_go, uint16_t missed, uint16_t bad, float step_us);

#endif /* PROTOCOL_H */
