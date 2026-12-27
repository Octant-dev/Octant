/**
 * @file    protocol.c
 * @brief   Packing, unpacking and finding the frames of protocol.h.
 *
 * Copyright (c) 2026 Arturo de los Rios.
 * Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
 */
#include "protocol.h"
#include <math.h>
#include <string.h>

uint16_t Crc16(const uint8_t *data, uint32_t length)
{
    uint16_t crc = 0xFFFFU;
    uint32_t i;
    uint32_t k;

    for (i = 0U; i < length; i++)
    {
        crc ^= (uint16_t)((uint16_t)data[i] << 8);
        for (k = 0U; k < 8U; k++)
        {
            crc = ((crc & 0x8000U) != 0U) ? (uint16_t)((crc << 1) ^ 0x1021U) : (uint16_t)(crc << 1);
        }
    }
    return crc;
}

/* ---- reading: byte by byte, so the processor's own byte order does not matter ---- */

static uint32_t GetU32(const uint8_t **p)
{
    const uint8_t *b = *p;
    *p += 4;
    return (uint32_t)b[0] | ((uint32_t)b[1] << 8) | ((uint32_t)b[2] << 16) | ((uint32_t)b[3] << 24);
}
static uint16_t GetU16(const uint8_t **p)
{
    const uint8_t *b = *p;
    *p += 2;
    return (uint16_t)((uint16_t)b[0] | (uint16_t)((uint16_t)b[1] << 8));
}
static float GetF32(const uint8_t **p)
{
    const uint32_t bits = GetU32(p);
    float v;
    (void)memcpy(&v, &bits, sizeof v);
    return v;
}
static float GetScaled(const uint8_t **p, float unit) { return (float)GetU16(p) * unit; }
static float GetAngle(const uint8_t **p) { return (float)(int16_t)GetU16(p) * 0.01F; }

/* ---- writing ---- */

static void PutU8(Frame *f, uint8_t v) { f->bytes[f->length] = v; f->length++; }
static void PutU16(Frame *f, uint16_t v) { PutU8(f, (uint8_t)(v & 0xFFU)); PutU8(f, (uint8_t)(v >> 8)); }
static void PutU32(Frame *f, uint32_t v) { PutU16(f, (uint16_t)(v & 0xFFFFU)); PutU16(f, (uint16_t)(v >> 16)); }
static void PutF32(Frame *f, float v) { uint32_t bits; (void)memcpy(&bits, &v, sizeof bits); PutU32(f, bits); }
static void PutScaled(Frame *f, float v, float unit)
{
    const float n = (v / unit) + 0.5F;
    PutU16(f, (n <= 0.0F) ? 0U : ((n >= 65535.0F) ? 65535U : (uint16_t)n));
}
static void PutSigned(Frame *f, float v, float unit)
{
    float n = v / unit;
    n = (n > 32767.0F) ? 32767.0F : ((n < -32767.0F) ? -32767.0F : n);
    PutU16(f, (uint16_t)(int16_t)((n < 0.0F) ? (n - 0.5F) : (n + 0.5F)));
}
static void Open(Frame *f, uint8_t id, uint32_t t_ms)
{
    f->length = 0U;
    PutU8(f, 0xAAU);
    PutU8(f, 0x55U);
    PutU8(f, id);
    PutU32(f, t_ms);
}
static void Close(Frame *f) { PutU16(f, Crc16(f->bytes, f->length)); }

/* ---- finding frames ---- */

static uint32_t LengthOf(uint8_t id)
{
    uint32_t payload = 0U;

    switch (id)
    {
        case MSG_SENSE:        payload = 62U; break;
        case MSG_ENGINES_IN:   payload = 60U; break;
        case MSG_ACTUATORS_IN: payload = 48U; break;
        default:               break;
    }
    return (payload == 0U) ? 0U : (payload + FRAME_OVERHEAD);
}

uint8_t Receiver_Push(Receiver *rx, uint8_t byte)
{
    uint8_t id = 0U;

    rx->bytes[rx->length] = byte;
    rx->length++;
    if (((rx->length == 1U) && (byte != 0xAAU)) || ((rx->length == 2U) && (byte != 0x55U)))
    {
        rx->length = (byte == 0xAAU) ? 1U : 0U;
    }
    else if ((rx->length == 3U) && (LengthOf(byte) == 0U))
    {
        rx->length = 0U;
        rx->bad++;
    }
    else if ((rx->length > 3U) && (rx->length == LengthOf(rx->bytes[2])))
    {
        const uint8_t *end = &rx->bytes[rx->length - 2U];
        if (GetU16(&end) == Crc16(rx->bytes, rx->length - 2U))
        {
            id = rx->bytes[2];
        }
        else
        {
            rx->bad++;
        }
        rx->length = 0U;
    }
    else
    {
        /* the frame goes on */
    }
    return id;
}

void Decode_Sense(const uint8_t *frame, Sense *out)
{
    const uint8_t *p = &frame[3];
    uint32_t i;

    out->t_ms = GetU32(&p);
    for (i = 0U; i < 3U; i++) { out->dv[i] = GetF32(&p); }
    for (i = 0U; i < 3U; i++) { out->turn[i] = GetF32(&p); }
    for (i = 0U; i < 3U; i++) { out->position[i] = (int32_t)GetU32(&p); }
    for (i = 0U; i < 3U; i++) { out->velocity[i] = GetF32(&p); }
    out->flags = GetU16(&p);
    for (i = 0U; i < 4U; i++) { out->stars[i] = (float)(int16_t)GetU16(&p) / 32767.0F; }
}

static void GetEngine(const uint8_t **p, EngineReading *e, float flow_unit)
{
    e->pressure = GetScaled(p, 0.01F);
    e->temperature = GetScaled(p, 1.0F);
    e->flow = GetScaled(p, flow_unit);
    e->mixture = GetScaled(p, 0.001F);
}

void Decode_Engines(const uint8_t *frame, EnginesIn *out)
{
    const uint8_t *p = &frame[7];
    uint32_t i;

    for (i = 0U; i < 2U; i++) { GetEngine(&p, &out->main[i], 0.1F); }
    for (i = 0U; i < 2U; i++) { GetEngine(&p, &out->upper[i], 0.01F); }
    for (i = 0U; i < 4U; i++) { out->srb_pressure[i] = GetScaled(&p, 0.01F); }
    for (i = 0U; i < 4U; i++) { out->srb_temperature[i] = GetScaled(&p, 1.0F); }
    out->core_propellant = GetF32(&p);
    out->upper_propellant = GetF32(&p);
}

void Decode_Actuators(const uint8_t *frame, ActuatorsIn *out)
{
    const uint8_t *p = &frame[7];
    uint32_t i;

    for (i = 0U; i < SURFACES; i++) { out->surface[i] = GetAngle(&p); }
    for (i = 0U; i < 2U; i++) { out->wing[i] = GetAngle(&p); }
    for (i = 0U; i < 2U; i++) { out->array[i] = GetAngle(&p); }
    out->gear = GetAngle(&p);
    out->height = GetF32(&p);
    out->pressure = GetF32(&p);
    out->attack = GetAngle(&p);
    out->slip = GetAngle(&p);
    for (i = 0U; i < 3U; i++) { out->heat[i] = GetScaled(&p, 1.0F); }
    out->landed = (uint8_t)(GetU16(&p) & 1U);
}

/* ---- the messages to the ground ---- */

void Encode_Rocket(Frame *f, uint32_t t_ms, uint8_t phase, const float q[4], const RocketCommand *c)
{
    uint32_t i;

    Open(f, MSG_ROCKET, t_ms);
    PutU8(f, phase);
    for (i = 0U; i < 4U; i++) { PutSigned(f, q[i], 1.0F / 32767.0F); }
    for (i = 0U; i < 2U; i++) { PutScaled(f, c->main_throttle[i], 0.01F); }
    for (i = 0U; i < 2U; i++) { PutScaled(f, c->upper_throttle[i], 0.01F); }
    for (i = 0U; i < 2U; i++) { PutSigned(f, c->main_pitch[i], 0.001F); PutSigned(f, c->main_yaw[i], 0.001F); }
    for (i = 0U; i < 2U; i++) { PutSigned(f, c->upper_pitch[i], 0.001F); PutSigned(f, c->upper_yaw[i], 0.001F); }
    PutU8(f, c->jets);
    PutU16(f, c->discretes);
    Close(f);
}

void Encode_Craft(Frame *f, uint32_t t_ms, uint8_t phase, const float q[4], const CraftCommand *c)
{
    uint32_t i;

    Open(f, MSG_CRAFT, t_ms);
    PutU8(f, phase);
    for (i = 0U; i < 4U; i++) { PutSigned(f, q[i], 1.0F / 32767.0F); }
    for (i = 0U; i < SURFACES; i++) { PutSigned(f, c->surface[i], 0.01F); }
    PutSigned(f, c->wing, 0.01F);
    PutSigned(f, c->array, 0.01F);
    PutSigned(f, c->gear, 0.01F);
    PutU32(f, c->thrusters);
    PutU8(f, c->discretes);
    Close(f);
}

void Encode_Nav(Frame *f, const NavReport *n)
{
    Open(f, MSG_NAV, n->t_ms);
    PutU32(f, (uint32_t)(int32_t)(n->latitude * 1e7));
    PutU32(f, (uint32_t)(int32_t)(n->longitude * 1e7));
    PutF32(f, n->altitude);
    PutF32(f, n->downrange);
    PutF32(f, n->speed_inertial);
    PutF32(f, n->speed_ground);
    PutF32(f, n->climb);
    PutF32(f, n->roll);
    PutF32(f, n->pitch);
    PutF32(f, n->heading);
    PutF32(f, n->apogee);
    PutF32(f, n->perigee);
    PutF32(f, n->inclination);
    PutF32(f, n->load);
    PutF32(f, n->dynamic_pressure);
    Close(f);
}

static void PutEngine(Frame *f, const EngineReading *e, float flow_unit, float thrust)
{
    PutScaled(f, e->pressure, 0.01F);
    PutScaled(f, e->temperature, 1.0F);
    PutScaled(f, e->flow, flow_unit);
    PutScaled(f, e->mixture, 0.001F);
    PutScaled(f, thrust, 0.1F);
}

void Encode_Engine(Frame *f, uint32_t t_ms, const EnginesIn *p, const float main_thrust[2], const float srb_thrust[4],
                   const float upper_thrust[2], float core_percent, float upper_percent)
{
    uint32_t i;

    Open(f, MSG_ENGINE, t_ms);
    for (i = 0U; i < 2U; i++) { PutEngine(f, &p->main[i], 0.1F, main_thrust[i]); }
    for (i = 0U; i < 4U; i++)
    {
        PutScaled(f, p->srb_pressure[i], 0.01F);
        PutScaled(f, p->srb_temperature[i], 1.0F);
        PutScaled(f, srb_thrust[i], 0.1F);
    }
    for (i = 0U; i < 2U; i++) { PutEngine(f, &p->upper[i], 0.01F, upper_thrust[i]); }
    PutScaled(f, core_percent, 0.01F);
    PutScaled(f, upper_percent, 0.01F);
    Close(f);
}

void Encode_Actuator(Frame *f, uint32_t t_ms, const ActuatorsIn *a)
{
    uint32_t i;

    Open(f, MSG_ACTUATOR, t_ms);
    for (i = 0U; i < SURFACES; i++) { PutSigned(f, a->surface[i], 0.01F); }
    for (i = 0U; i < 2U; i++) { PutSigned(f, a->wing[i], 0.01F); }
    for (i = 0U; i < 2U; i++) { PutSigned(f, a->array[i], 0.01F); }
    PutSigned(f, a->gear, 0.01F);
    Close(f);
}

void Encode_Entry(Frame *f, uint32_t t_ms, const EntryReport *e)
{
    uint32_t i;

    Open(f, MSG_ENTRY, t_ms);
    PutF32(f, e->mach);
    PutSigned(f, e->attack_wanted, 0.01F);
    PutSigned(f, e->attack, 0.01F);
    PutSigned(f, e->bank_wanted, 0.01F);
    PutSigned(f, e->bank, 0.01F);
    PutF32(f, e->range);
    PutF32(f, e->aside);
    PutF32(f, e->pressure);
    PutF32(f, e->height);
    for (i = 0U; i < 3U; i++) { PutScaled(f, e->heat[i], 1.0F); }
    PutScaled(f, e->speed_brake, 0.01F);
    Close(f);
}

void Encode_Health(Frame *f, uint32_t t_ms, uint16_t faults, float time_to_go, uint16_t missed, uint16_t bad, float step_us)
{
    Open(f, MSG_HEALTH, t_ms);
    PutU16(f, faults);
    PutF32(f, time_to_go);
    PutU16(f, missed);
    PutU16(f, bad);
    PutScaled(f, step_us, 0.5F);
    Close(f);
}
