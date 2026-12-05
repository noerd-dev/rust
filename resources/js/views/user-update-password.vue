<script setup lang="ts">
import { computed, ref } from 'vue'
import { EyeIcon, EyeSlashIcon } from '@heroicons/vue/24/outline'
import { useScreen } from '../composables/useScreen'
import { useModel } from '../composables/useModel'
import { __ } from '../runtime/i18n'
import Button from '../components/ui/Button.vue'
import InputError from '../components/ui/InputError.vue'
import InputLabel from '../components/ui/InputLabel.vue'
import SuccessIndicator from '../components/ui/SuccessIndicator.vue'
import TextInput from '../components/ui/TextInput.vue'

/** Sets a user's password (super admin, or the person on their own record). */
const screen = useScreen()
const props = computed(() => screen.props.value)
const password = useModel<string>('password')
const passwordConfirmation = useModel<string>('password_confirmation')
const visible = ref(false)
const copied = ref(false)

function generate(): void {
    visible.value = true
    copied.value = false
    void screen.call('generatePassword')
}

function copy(): void {
    void navigator.clipboard.writeText(screen.state.password ?? '')
    copied.value = true
    setTimeout(() => (copied.value = false), 2000)
}
</script>

<template>
    <section :class="{ hidden: !props.canSetPassword }">
        <header>
            <div class="text-lg font-medium text-gray-900">
                {{ __('Set Password') }}
            </div>

            <p class="mt-1 text-sm text-gray-600">
                {{ __("Overwrites the user's password. Can only be set by administrators.") }}
            </p>
        </header>

        <dl v-if="props.targetUser" class="mt-4 divide-y divide-gray-100 rounded-sm border border-gray-200 bg-gray-50 text-sm">
            <div class="flex gap-4 px-3 py-2">
                <dt class="w-24 shrink-0 text-gray-500">{{ __('Name') }}</dt>
                <dd class="min-w-0 truncate font-medium text-gray-900">{{ props.targetUser.name }}</dd>
            </div>
            <div class="flex gap-4 px-3 py-2">
                <dt class="w-24 shrink-0 text-gray-500">{{ __('Email') }}</dt>
                <dd class="min-w-0 truncate font-medium text-gray-900">{{ props.targetUser.loginName }}</dd>
            </div>
        </dl>

        <form class="mt-6 space-y-6" @submit.prevent="screen.call('updatePassword')">
            <!-- Password -->
            <div>
                <InputLabel for="password" :value="__('Password')" />
                <div class="flex items-center gap-2">
                    <div class="relative min-w-0 flex-1">
                        <TextInput
                            id="password"
                            v-model="password"
                            :type="visible ? 'text' : 'password'"
                            name="password"
                            required
                            autocomplete="new-password"
                            :placeholder="__('Password')"
                            class="mt-1 block w-full pr-10! font-mono"
                        />
                        <button
                            type="button"
                            :title="visible ? __('Hide password') : __('Show password')"
                            class="absolute inset-y-0 right-0 mt-1 flex cursor-pointer items-center px-3 text-gray-500 hover:text-gray-700"
                            @click="visible = !visible"
                        >
                            <EyeIcon v-if="!visible" class="h-4 w-4" />
                            <EyeSlashIcon v-else class="h-4 w-4" />
                        </button>
                    </div>
                    <Button variant="secondary" icon="arrow-path" loading-target="generatePassword" class="mt-1 shrink-0" @click="generate">
                        {{ __('Generate password') }}
                    </Button>
                    <Button v-show="screen.state.password" variant="secondary" icon="clipboard-document" class="mt-1 shrink-0" @click="copy">
                        <span v-if="!copied">{{ __('Copy') }}</span>
                        <span v-else>{{ __('Copied') }}</span>
                    </Button>
                </div>
                <InputError :messages="screen.errors.value.password ?? null" class="mt-2" />
            </div>

            <!-- Confirm Password -->
            <div>
                <InputLabel for="password_confirmation" :value="__('Confirm password')" />
                <TextInput
                    id="password_confirmation"
                    v-model="passwordConfirmation"
                    :type="visible ? 'text' : 'password'"
                    name="password_confirmation"
                    required
                    autocomplete="new-password"
                    :placeholder="__('Confirm password')"
                    class="mt-1 block w-full font-mono"
                />
                <InputError :messages="screen.errors.value.password_confirmation ?? null" class="mt-2" />
            </div>

            <div class="flex items-center gap-4">
                <Button>{{ __('Save password') }}</Button>

                <SuccessIndicator class="mt-2 mr-2" />
            </div>
        </form>
    </section>
</template>
