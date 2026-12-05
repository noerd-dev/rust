<script setup lang="ts">
import { computed } from 'vue'
import { useScreen } from '../composables/useScreen'
import { __ } from '../runtime/i18n'
import NoerdScreen from '../components/NoerdScreen.vue'
import Checkbox from '../components/ui/Checkbox.vue'
import InputError from '../components/ui/InputError.vue'
import SelectInput from '../components/ui/SelectInput.vue'
import DetailView from '../components/detail/DetailView.vue'
import { useModel, writeModel } from '../composables/useModel'
import type { ScreenPayload } from '../runtime/screen'

/**
 * noerd::noerd-user-detail: the user form plus the initial password of an
 * account without e-mail, the password-mail opt-in of a new user, the
 * `user-below-form` slot and the tenant access rows.
 */
const screen = useScreen()
const sendPasswordResetMail = useModel('sendPasswordResetMail')

const tenants = computed(() => Object.values(screen.state.possibleTenants ?? {}) as Array<{ id: number | string; name: string; hasAccess: boolean; selectedProfile: string | null }>)
const profileOptions = computed(() => (screen.props.value.profileOptions ?? []) as Array<{ value: string; label: string }>)
const belowForm = computed(() => (screen.props.value.userBelowForm ?? []) as ScreenPayload[])

// Bound live to possibleTenants.{id}.{key}.
function tenantValue(id: number | string, key: 'hasAccess' | 'selectedProfile'): unknown {
    return screen.get(`possibleTenants.${id}.${key}`)
}

function setTenantValue(id: number | string, key: 'hasAccess' | 'selectedProfile', value: unknown): void {
    writeModel(screen, `possibleTenants.${id}.${key}`, value, { live: true })
}
</script>

<template>
    <DetailView>
        <template #tab1>
            <div v-if="screen.state.initialPassword !== null" class="rounded-lg border border-amber-200 bg-amber-50 p-4 text-sm text-amber-900">
                <p>{{ __('This account has no e-mail address, so no link could be sent. Hand this password to the person — it is shown only once:') }}</p>
                <p class="mt-2 font-mono text-base font-semibold select-all">{{ screen.state.initialPassword }}</p>
            </div>

            <Checkbox v-if="!screen.state.modelId" v-model="sendPasswordResetMail" name="sendPasswordResetMail">
                {{ __('Send the user an email with a link to set their password (accounts with an e-mail address).') }}
            </Checkbox>

            <p v-if="!screen.state.accountEditable" class="text-sm text-gray-500">
                {{ __('Name, e-mail and username belong to the person — they change them in their profile.') }}
            </p>

            <NoerdScreen v-for="child in belowForm" :key="child.mount ?? child.id" :payload="child" />

            <div class="py-8 pt-4">
                <div class="pb-4">
                    {{ __('Access to the following tenants:') }}
                </div>
                <fieldset class="pl-2">
                    <div v-for="tenant in tenants" :key="`tenant-access-${tenant.id}`" class="max-w-2xl space-y-5">
                        <div class="relative flex items-start py-1">
                            <div class="my-auto flex h-6 items-center">
                                <Checkbox :model-value="tenantValue(tenant.id, 'hasAccess')"
                                    @update:model-value="setTenantValue(tenant.id, 'hasAccess', $event)" :name="String(tenant.id)">
                                    {{ tenant.name }}
                                </Checkbox>
                            </div>

                            <div class="ml-auto">
                                <SelectInput
                                    :model-value="tenantValue(tenant.id, 'selectedProfile')"
                                    @update:model-value="setTenantValue(tenant.id, 'selectedProfile', $event)"
                                    class="mt-0! w-48!"
                                    :class="{ 'opacity-50': !tenant.hasAccess }"
                                >
                                    <option v-for="option in profileOptions" :key="option.value" :value="option.value">{{ option.label }}</option>
                                </SelectInput>
                            </div>
                        </div>
                    </div>
                </fieldset>
                <InputError :messages="screen.errors.value.tenantAccess ?? []" class="mt-2" />
            </div>
        </template>
    </DetailView>
</template>
