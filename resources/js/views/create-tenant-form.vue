<script setup lang="ts">
import { onBeforeUnmount, watch } from 'vue'
import { useScreen } from '../composables/useScreen'
import { useModel } from '../composables/useModel'
import { __ } from '../runtime/i18n'
import Button from '../components/ui/Button.vue'
import InputError from '../components/ui/InputError.vue'
import InputLabel from '../components/ui/InputLabel.vue'
import TextInput from '../components/ui/TextInput.vue'

/** Creates a tenant; after the success notice it lands on the new tenant's app overview. */
const screen = useScreen()
const name = useModel<string>('name')

// x-init="setTimeout(() => $wire.goHome(), 1500)" of the success notice.
let timer: ReturnType<typeof setTimeout> | null = null
watch(
    () => !!screen.state.showSuccess,
    (shown) => {
        if (shown && timer === null) {
            timer = setTimeout(() => void screen.call('goHome'), 1500)
        }
    },
    { immediate: true },
)
onBeforeUnmount(() => {
    if (timer !== null) {
        clearTimeout(timer)
    }
})
</script>

<template>
    <section>
        <header>
            <p class="text-sm text-gray-600">
                {{ __('A new tenant contains its own master and transactional data, but can be managed with the same users.') }}
            </p>
        </header>

        <form class="mt-6 space-y-6" @submit.prevent="screen.call('createTenant')">
            <div>
                <InputLabel for="name" :value="__('New Tenant Name')" />
                <TextInput id="name" v-model="name" name="name" type="text" class="mt-1 block w-full" required autofocus autocomplete="name" />
                <InputError class="mt-2" :messages="screen.errors.value.name ?? null" />
            </div>

            <div class="flex items-center gap-4">
                <Button>{{ __('Create New Tenant') }}</Button>
            </div>
        </form>

        <div v-if="screen.state.showSuccess" class="rounded-md bg-green-50 p-4 mt-6">
            <div class="flex">
                <div class="shrink-0">
                    <svg class="h-5 w-5 text-green-400" viewBox="0 0 20 20" fill="currentColor">
                        <path
                            fill-rule="evenodd"
                            d="M10 18a8 8 0 100-16 8 8 0 000 16zm3.857-9.809a.75.75 0 00-1.214-.882l-3.483 4.79-1.88-1.88a.75.75 0 10-1.06 1.061l2.5 2.5a.75.75 0 001.137-.089l4-5.5z"
                            clip-rule="evenodd"
                        />
                    </svg>
                </div>
                <div class="ml-3">
                    <p class="text-sm font-medium text-green-800">
                        {{ __('Tenant successfully created. Redirecting...') }}
                    </p>
                </div>
            </div>
        </div>
    </section>
</template>
